import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { createInterface } from "node:readline";
import path from "node:path";

const [binArg, rootArg, allowedArg, inputArg, outsideArg, screenshotArg] = process.argv.slice(2);
if (!screenshotArg || !process.env.ARTCRAFT_AI_MODEL) throw Error("Uso: verify-assistant.mjs BIN ESTADO CARPETA DOCX DOCX-EXTERNO CAPTURA; configura el proveedor.");
const [bin, root, allowed, input, outside, screenshot] = [binArg, rootArg, allowedArg, inputArg, outsideArg, screenshotArg].map(item => path.resolve(item));
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const engineExe = path.join(bin, "craft-server.exe");
const engine = spawn(engineExe, ["--data-dir", root], { stdio: "ignore", windowsHide: true });
const read = output => JSON.parse(output);

function craft(...args) {
  const result = spawnSync(path.join(bin, "craftctl.exe"), ["--data-dir", root, ...args], { encoding: "utf8", timeout: 8000, windowsHide: true });
  if (result.status !== 0) throw Error(result.stderr || String(result.error));
  return read(result.stdout);
}

async function wait(label, condition, deadline = 60000) {
  const end = performance.now() + deadline;
  let last;
  while (performance.now() < end) {
    try { const value = await condition(); if (value) return value; }
    catch (error) { last = error; }
    await pause(200);
  }
  throw Error(label, { cause: last });
}

function mcp() {
  const process = spawn(engineExe, ["mcp", "--data-dir", root], { windowsHide: true, stdio: ["pipe","pipe","inherit"] });
  const lines = createInterface({ input: process.stdout })[Symbol.asyncIterator]();
  let next = 0;
  return { process, async request(method, params = {}) {
    const id = ++next;
    process.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params })+"\n");
    const row = await Promise.race([lines.next(), pause(20000).then(() => { throw Error("MCP agotó el plazo"); })]);
    assert.ok(!row.done);
    const message = read(row.value);
    assert.equal(message.id, id);
    return message;
  }};
}

async function runTool(session, name, args) {
  const answer = await session.request("tools/call", { name, arguments: args });
  assert.ok(answer.result, JSON.stringify(answer));
  const text = answer.result.content[0].text;
  return answer.result.isError ? { error: text } : { value: read(text) };
}

async function debugPort() {
  const server = createServer().listen(0, "127.0.0.1");
  await once(server, "listening");
  const port = server.address().port;
  await new Promise(done => server.close(done));
  return port;
}

async function connect(port) {
  const target = await wait("No arrancó WebView2", async () => {
    const response = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(850) });
    return (await response.json()).find(item => item.type === "page" && !item.url.startsWith("about:"));
  });
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((ok, fail) => {
    socket.addEventListener("open", ok, { once: true });
    socket.addEventListener("error", fail, { once: true });
  });
  let next = 0;
  async function send(method, params = {}) {
    const id = ++next;
    return new Promise((ok, fail) => {
      const timer = setTimeout(() => {
        socket.removeEventListener("message", handler);
        fail(Error(method + " agotó el plazo"));
      }, 9000);
      function handler(event) {
        const response = read(event.data);
        if (response.id !== id) return;
        socket.removeEventListener("message", handler);
        clearTimeout(timer);
        if (response.error) fail(Error(response.error.message));
        else ok(response.result);
      }
      socket.addEventListener("message", handler);
      socket.send(JSON.stringify({ id, method, params }));
    });
  }
  async function evaluate(expression) {
    const result = await send("Runtime.evaluate", { expression, returnByValue: true });
    if (result.exceptionDetails) throw Error(result.exceptionDetails.text);
    return result.result.value;
  }
  return {
    socket, send, evaluate,
    click: label => evaluate(`[...document.querySelectorAll('button')].find(b => b.textContent.trim() === ${JSON.stringify(label)})?.click()`),
    async type(field, value) {
      await evaluate(`document.querySelector('[data-testid=' + ${JSON.stringify(field)} + ']').focus()`);
      await send("Input.insertText", { text: value });
    },
  };
}

let desktop, browser, session;
try {
  await wait("No se inició el motor", () => craft("status"));
  session = mcp();
  const initialized = await session.request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"fase4",version:"1"}});
  assert.equal(initialized.result.protocolVersion,"2025-06-18");
  session.process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
  const tools = (await session.request("tools/list")).result.tools;
  assert.equal(tools.length, 4);
  assert.equal((await session.request("tools/call", { name:"install", arguments:{ app:"wordcraft" } })).error.code, -32602);
  assert.match((await runTool(session,"preview_word_pdf",{input})).error,/autoriza primero/);
  craft("automation","allow",allowed);
  assert.match((await runTool(session,"preview_word_pdf",{input:outside})).error,/fuera de la carpeta autorizada/);
  const baseline = craft("jobs","list").length;
  const test = await runTool(session,"preview_word_pdf",{input});
  assert.ok(test.value?.id, test.error);
  assert.match((await runTool(session,"execute_preview",{preview_id:test.value.id,confirm:false})).error,/confirmación explícita/);
  assert.equal(craft("jobs","list").length, baseline);
  craft("automation","revoke");
  craft("automation","allow",allowed);
  assert.match((await runTool(session,"execute_preview",{preview_id:test.value.id,confirm:true})).error,/revocada/);
  console.log("MCP: permiso inicial, ruta externa, instalación, falta de confirmación y revocación rechazados.");

  const port = await debugPort();
  desktop = spawn(path.join(bin,"artcraft-desktop.exe"), ["--data-dir",root], {
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port}`, WEBVIEW2_USER_DATA_FOLDER:path.join(root,"test-webview") },
    stdio: "ignore",
  });
  browser = await connect(port);
  await wait("No se conectó el panel", async () => (await browser.evaluate("document.body.innerText")).includes("Motor conectado"));
  await browser.click("✧Asistente");
  await wait("No se mostró el asistente", () => browser.evaluate("!!document.querySelector('[data-testid=assistant-prompt]')"));
  await browser.type("assistant-prompt", "Convert my Word DOCX to PDF with WordCraft and inspect its pages with PdfCraft.");
  await browser.click("Preparar borrador");
  await wait("No se generó un borrador de IA admitido", async () => {
    const state = await browser.evaluate("({error:document.querySelector('[role=alert]')?.textContent,draft:document.querySelector('[data-testid=assistant-draft]')?.textContent})");
    if (state.error) throw Error(state.error);
    return state.draft?.includes("WordCraft → PdfCraft");
  }, 75000);
  await browser.type("assistant-input", input);
  await browser.click("Previsualizar");
  await wait("OpenUI no mostró la vista previa autorizada", async () => {
    const state = await browser.evaluate("({error:document.querySelector('[role=alert]')?.textContent,preview:document.querySelector('[data-testid=assistant-preview]')?.textContent})");
    if (state.error) throw Error(state.error);
    return state.preview?.includes("document.pdf") && state.preview?.includes("pdf-report.json");
  }, 25000);
  assert.equal(craft("jobs","list").length, baseline);
  const capture = await browser.send("Page.captureScreenshot",{format:"png"});
  writeFileSync(screenshot,Buffer.from(capture.data,"base64"));
  await browser.click("Confirmar y ejecutar");
  const id = await wait("El panel no recibió el trabajo", () => browser.evaluate("document.querySelector('[data-testid=assistant-job]')?.dataset.jobId"));
  const job = await wait("El trabajo del asistente no terminó", () => {
    const job = craft("jobs","show",id);
    if (job.state === "failed") throw Error(job.error);
    return job.state === "completed" ? job : null;
  }, 150000);
  assert.equal(job.automation,true);
  assert.equal(job.artifacts.length,2);
  const report = read(readFileSync(job.artifacts[1].path,"utf8"));
  assert.ok(report.pages > 0);
  assert.equal((await runTool(session,"automation_job",{id})).value.state,"completed");
  console.log(`Panel: borrador IA, vista previa OpenUI y trabajo confirmado ${id}, ${report.pages} páginas.`);

  const throughMcp = await runTool(session,"preview_word_pdf",{input});
  const executed = await runTool(session,"execute_preview",{preview_id:throughMcp.value.id,confirm:true});
  assert.ok(executed.value?.[0]?.id, executed.error);
  assert.match((await runTool(session,"execute_preview",{preview_id:throughMcp.value.id,confirm:true})).error,/consumida/);
  const mcpId = executed.value[0].id;
  await wait("El trabajo MCP no terminó", async () => (await runTool(session,"automation_job",{id:mcpId})).value?.state === "completed",150000);
  console.log("MCP: ejecución confirmada, estado visible y reenvío rechazado, " + mcpId);
} finally {
  browser?.socket.close();
  desktop?.kill();
  session?.process.kill();
  engine.kill();
}
