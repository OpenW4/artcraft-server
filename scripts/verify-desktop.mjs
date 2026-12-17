import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import net from "node:net";
import path from "node:path";

const [binArg, rootArg, docxArg, screenshotArg] = process.argv.slice(2);
if (!screenshotArg) throw Error("Uso: node scripts/verify-desktop.mjs BIN DATOS DOCX CAPTURA");
const [bin, root, docx, screenshot] = [binArg, rootArg, docxArg, screenshotArg].map(value => path.resolve(value));
const marker = path.join(root, "jobs", "recovery-test.ready");
const release = path.join(root, "jobs", "recovery-test.continue");
assert.ok(!existsSync(marker), "Se requiere una carpeta de pruebas limpia");
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

async function until(label, test, milliseconds = 45000) {
  const limit = performance.now() + milliseconds;
  let last;
  while (performance.now() < limit) {
    try {
      const value = await test();
      if (value) return value;
    } catch (error) { last = error; }
    await pause(170);
  }
  throw Error(label, { cause: last });
}

function craft(...args) {
  const result = spawnSync(path.join(bin, "craftctl.exe"), ["--data-dir", root, ...args], { encoding: "utf8", timeout: 8000, windowsHide: true });
  if (result.status !== 0) throw Error(result.stderr || String(result.error));
  return JSON.parse(result.stdout);
}

class CDP {
  constructor(socket) {
    this.socket = socket;
    this.pending = new Map();
    this.next = 0;
    socket.addEventListener("message", message => {
      const response = JSON.parse(message.data);
      const pending = this.pending.get(response.id);
      if (!pending) return;
      this.pending.delete(response.id);
      clearTimeout(pending.timer);
      if (response.error) pending.reject(Error(response.error.message));
      else pending.resolve(response.result);
    });
  }
  send(method, params = {}) {
    const id = ++this.next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(Error("CDP agotó el plazo: " + method));
      }, 8000);
      this.pending.set(id, { resolve, reject, timer });
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }
  async read(expression) {
    const result = await this.send("Runtime.evaluate", { expression, returnByValue: true });
    if (result.exceptionDetails) throw Error(result.exceptionDetails.text);
    return result.result.value;
  }
  click(label) {
    return this.read(`[...document.querySelectorAll('button')].find(b => b.textContent.trim().includes(${JSON.stringify(label)}))?.click()`);
  }
  async capture(file) {
    const result = await this.send("Page.captureScreenshot", { format: "png" });
    writeFileSync(file, Buffer.from(result.data, "base64"));
  }
}

async function port() {
  const listener = net.createServer();
  listener.listen(0, "127.0.0.1");
  await once(listener, "listening");
  const selected = listener.address().port;
  await new Promise(resolve => listener.close(resolve));
  return selected;
}

let current;
let enginePid;
async function launch() {
  const debug = await port();
  const process = spawn(path.join(bin, "artcraft-desktop.exe"), ["--data-dir", root], {
    env: {
      ...globalThis.process.env,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debug}`,
      WEBVIEW2_USER_DATA_FOLDER: path.join(root, "test-webview"),
      ARTCRAFT_TEST_PAUSE_AFTER_FIRST: "1",
    },
    stdio: "ignore",
  });
  current = { process };
  const target = await until("No apareció el WebView2 del panel", async () => {
    const response = await fetch(`http://127.0.0.1:${debug}/json/list`, { signal: AbortSignal.timeout(900) });
    return (await response.json()).find(item => item.type === "page" && !item.url.startsWith("about:"));
  });
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });
  current.cdp = new CDP(socket);
  return current.cdp;
}

async function closeWindow() {
  const { process, cdp } = current;
  const exit = once(process, "exit");
  const result = spawnSync("powershell.exe", [
    "-NoProfile", "-NonInteractive", "-Command",
    `$app=Get-Process -Id ${process.pid} -ErrorAction Stop; if (!$app.CloseMainWindow()) {exit 1}`,
  ], { encoding: "utf8", windowsHide: true, timeout: 10000 });
  assert.equal(result.status, 0, result.stderr);
  const [code] = await Promise.race([exit, pause(12000).then(() => { throw Error("El cierre de la ventana no terminó el panel"); })]);
  assert.equal(code, 0);
  cdp.socket.close();
  current = null;
}

async function submitInPanel(cdp) {
  await cdp.click("Nuevo trabajo");
  await until("No se abrió el formulario", () => cdp.read("!!document.querySelector('dialog[open] textarea')"));
  await cdp.read("document.querySelector('dialog textarea').focus()");
  await cdp.send("Input.insertText", { text: docx });
  await cdp.click("Enviar a la cola");
  await until("El trabajo no se envió desde el panel", () => cdp.read("!document.querySelector('dialog[open]')"));
}

function rowState(cdp, id) {
  return cdp.read(`document.querySelector('tr[data-job-id="' + ${JSON.stringify(id)} + '"]')?.dataset.state`);
}

let previous;
async function waitForCheckpoint(cdp) {
  const id = await until("WordCraft no confirmó el primer paso", () => {
    if (!existsSync(marker)) return;
    const id = readFileSync(marker, "utf8").trim();
    return id && id !== previous ? id : undefined;
  }, 120000);
  previous = id;
  await until("No se reflejó la ejecución en la ventana", async () => (await rowState(cdp, id)) === "running");
  const job = craft("jobs", "show", id);
  assert.equal(job.artifacts.length, 1);
  return job;
}

try {
  let cdp = await launch();
  await until("No apareció el control para iniciar el motor", () => cdp.read("document.body.innerText.includes('Iniciar motor')"));
  await cdp.click("Iniciar motor");
  await until("El panel no pudo iniciar su motor independiente", () => cdp.read("document.body.innerText.includes('Motor conectado')"));
  enginePid = craft("status").pid;
  assert.ok(Number.isInteger(enginePid));
  assert.ok(await cdp.read("!!document.querySelector('[data-testid=openui-summary]')"));
  await cdp.click("Aplicaciones");
  await until("No se mostró el inventario del motor", () => cdp.read("document.body.innerText.includes('NoteCraft') && document.body.innerText.includes('Instalada')"));
  await cdp.click("Trabajos");
  const external = craft("jobs", "submit", "word-pdf-report", docx)[0];
  const first = await waitForCheckpoint(cdp);
  assert.equal(first.id, external.id);
  writeFileSync(release, first.id);
  await until("El panel no reflejó el fin del trabajo sin recargar", async () => (await rowState(cdp, first.id)) === "completed");
  console.log("Seguimiento en WebView2: en ejecución → completado, sin recargar, " + first.id);

  await submitInPanel(cdp);
  const second = await waitForCheckpoint(cdp);
  await closeWindow();
  assert.equal(craft("status").pid, enginePid);
  assert.equal(craft("jobs", "show", second.id).state, "running");
  writeFileSync(release, second.id);
  const done = await until("El trabajo no terminó con la ventana cerrada", () => {
    const job = craft("jobs", "show", second.id);
    if (job.state === "completed") return job;
    if (job.state === "failed") throw Error(job.error);
  });
  assert.equal(done.artifacts.length, 2);
  assert.equal(done.attempts, 2);
  assert.equal(done.recoveries, 0);
  assert.equal(craft("status").pid, enginePid);
  console.log("Ventana cerrada: el mismo PID completó dos pasos, " + second.id);

  cdp = await launch();
  await until("Al reabrir no se mostró el resultado persistido", async () => (await rowState(cdp, second.id)) === "completed");
  await cdp.capture(screenshot);
  await closeWindow();
  console.log("Reapertura: resultado visible y captura guardada.");
} finally {
  if (current) {
    current.cdp?.socket.close();
    if (current.process.exitCode === null) current.process.kill();
  }
  if (enginePid) {
    assert.equal(craft("status").pid, enginePid);
    process.kill(enginePid);
  }
}

