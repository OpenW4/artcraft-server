import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { AssistantView } from "./assistant";
import { api } from "./api";
import { LiveSummary, Status, applications, workflows } from "./design";
import { MaintenanceView } from "./maintenance";
import { SettingsView, readSettings, saveSettings } from "./settings";
import { ApplicationsView, FlowsView, JobsView } from "./jobs";
import "./style.css";

const pages = [
  ["jobs", "Trabajos", "≡"],
  ["assistant", "Asistente", "✧"],
  ["apps", "Aplicaciones", "⊞"],
  ["flows", "Flujos", "⇥"],
  ["diagnostics", "Diagnóstico", "⊙"],
  ["settings", "Ajustes", "⚙"],
];
const englishPages = { jobs: "Jobs", assistant: "Assistant", apps: "Applications", flows: "Workflows", diagnostics: "Diagnostics", settings: "Settings" };

const descriptions = {
  assistant: "Prepara y revisa un flujo antes de enviarlo al motor.",
  jobs: "Consulta el avance y los resultados de tus ejecuciones locales.",
  apps: "Administra los paquetes x64 que utiliza el motor.",
  flows: "Elige qué procesar y el formato que quieres obtener.",
  diagnostics: "Consulta el estado del motor y administra sus copias de seguridad.",
  settings: "Configura el perfil y la presentación del panel.",
};

function useDashboard() {
  const [snapshot, setSnapshot] = useState(null);
  const [connection, setConnection] = useState({ state: "queued", message: "Conectando" });
  const [lastSync, setLastSync] = useState(null);
  function accept(data) {
    setSnapshot(data);
    setConnection({ state: "completed", message: "Motor conectado" });
    setLastSync(new Date());
  }
  useEffect(() => {
    let active = true;
    let timer;
    async function poll() {
      try {
        const data = await api.snapshot();
        if (active) accept(data);
      } catch (error) {
        if (active) setConnection({ state: "failed", message: "Motor desconectado", error: String(error) });
      } finally {
        if (active) timer = setTimeout(poll, 750);
      }
    }
    poll();
    return () => { active = false; clearTimeout(timer); };
  }, []);
  return { snapshot, connection, lastSync, accept };
}

function EditorUpdates({ updates, english }) {
  const [dismissed, setDismissed] = useState("");
  const running = updates.filter(update => ["checking", "updating"].includes(update.phase));
  const notices = updates.filter(update => ["waiting", "failed", "complete", "superseded"].includes(update.phase));
  const signature = JSON.stringify(notices);
  const showNotices = dismissed !== signature && notices.length > 0;
  if (!running.length && !showNotices) return null;
  const appName = id => applications[id]?.[0] ?? id;
  return <aside className="editor-update-card" role="status" aria-live="polite">
    {running.map(item => <div className="editor-update-progress" key={item.app}>
      <strong>{item.phase === "checking"
        ? (english ? "Checking for updates" : "Buscando actualizaciones")
        : (english ? "Updating" : "Actualizando")} {appName(item.app)}</strong>
      <progress aria-label={(english ? "Update progress for " : "Progreso de actualización de ") + appName(item.app)}
        max={100} value={item.progress > 10 ? item.progress : undefined} />
      <span>{item.phase === "checking" ? (english ? "Checking catalog" : "Comprobando catálogo")
        : item.progress < 60 ? (english ? "Transferring package…" : "Transfiriendo paquete…")
        : item.progress < 75 ? (english ? "Verifying package…" : "Verificando paquete…")
        : item.progress < 90 ? (english ? "Preparing installation…" : "Preparando instalación…")
        : (english ? "Checking executable…" : "Comprobando ejecutable…")}</span>
    </div>)}
    {showNotices && <>
      {notices.map(item => <p key={item.app}>{item.phase === "waiting"
        ? (english ? "Update ready. Close " : "Actualización lista. Cierra ") + appName(item.app) + (english ? " to apply it." : " para aplicarla.")
        : item.phase === "complete"
          ? appName(item.app) + (english ? " updated. The new version will open next time." : " actualizado. La nueva versión se abrirá la próxima vez.")
          : item.phase === "superseded"
            ? (english ? "The active version changed during the update: " : "La versión activa cambió durante la actualización de ") + appName(item.app)
            : (english ? "Could not update " : "No se pudo actualizar ") + appName(item.app)}
        {item.error && <small>{item.error}</small>}</p>)}
      <button type="button" onClick={() => setDismissed(signature)}>{english ? "Dismiss" : "Cerrar aviso"}</button>
    </>}
  </aside>;
}

function NewJob({ initial, close, submit, busy, apps, error }) {
  const [workflow, setWorkflow] = useState(initial);
  const [paths, setPaths] = useState("");
  const [pickerError, setPickerError] = useState("");
  const dialog = useRef(null);
  const flow = workflows.find(item => item.id === workflow);
  const missing = flow.apps.filter(name => !apps.some(app => app.app === name && app.managed_files_present));
  const inputs = paths.split(/\r?\n/).map(path => path.trim()).filter(Boolean);
  useEffect(() => { dialog.current.showModal(); }, []);
  async function choose() {
    try {
      const result = await api.choose(flow);
      if (result) setPaths([result].flat().join("\n"));
    } catch (error) {
      setPickerError(String(error));
    }
  }
  return <dialog ref={dialog} onCancel={event => { event.preventDefault(); if (!busy) close(); }}>
    <form onSubmit={event => { event.preventDefault(); submit(workflow, inputs); }}>
      <div className="dialog-head"><div><h2>Nuevo trabajo</h2><p className="muted">{flow.input} <span aria-hidden="true">→</span> {flow.output}</p></div><button type="button" className="quiet" aria-label="Cerrar formulario" disabled={busy} onClick={close}>Cerrar</button></div>
      <label>Flujo<select value={workflow} onChange={event => { setWorkflow(event.target.value); setPaths(""); }}>{workflows.map(item => <option value={item.id} key={item.id}>{item.name}</option>)}</select></label>
      <label>Rutas de entrada<textarea value={paths} onChange={event => setPaths(event.target.value)} placeholder="Una ruta absoluta por línea" rows={4} /></label>
      <button type="button" className="secondary" onClick={choose} disabled={busy}>{flow.directory ? "Elegir carpetas" : "Elegir archivos"}</button>
      {missing.length > 0 && <p className="error-message">Instala {missing.map(app => applications[app][0]).join(", ")} desde Aplicaciones.</p>}
      {(pickerError || error) && <p className="error-message" role="alert">{pickerError || error}</p>}
      <footer className="dialog-foot"><span className="muted">{inputs.length} entradas</span><button className="primary" disabled={busy || !inputs.length || inputs.length > 20 || missing.length > 0}>{busy ? "Enviando…" : "Enviar a la cola"}</button></footer>
    </form>
  </dialog>;
}

function Desktop() {
  const { snapshot, connection, lastSync, accept } = useDashboard();
  const [page, setPage] = useState("jobs");
  const [selected, setSelected] = useState(null);
  const [newFlow, setNewFlow] = useState(null);
  const [busy, setBusy] = useState(false);
  const [packageTask, setPackageTask] = useState(null);
  const [error, setError] = useState("");
  const [settings, setSettings] = useState(readSettings);
  const [tabs, setTabs] = useState([]);
  const [activeTab, setActiveTab] = useState(null);
  const english = settings.language === "en";
  const label = (es, en) => english ? en : es;
  useEffect(() => {
    document.documentElement.lang = settings.language;
    document.documentElement.dataset.theme = settings.theme;
    document.documentElement.style.zoom = Number(settings.scale) / 100;
  }, [settings]);
  const jobs = snapshot?.jobs ?? [];
  const apps = snapshot?.apps ?? [];
  const connected = connection.state === "completed";
  const title = english ? englishPages[page] : pages.find(([id]) => id === page)?.[1];
  const tabSurface = useRef(null);
  const layoutQueue = useRef(Promise.resolve());
  const closeAfterLayout = useRef(null);
  useEffect(() => {
    if (!tabs.length) return;
    let disposed = false;
    let timer;
    async function refreshTabs() {
      try {
        const open = await api.openTabs();
        if (disposed) return;
        const closed = tabs.filter(app => !open.includes(app));
        if (closed.length) {
          setTabs(current => current.filter(app => !closed.includes(app)));
          setActiveTab(current => closed.includes(current) ? null : current);
        }
      } catch {
        // Keep the visible tabs if the desktop bridge momentarily fails.
      }
      if (!disposed) timer = setTimeout(refreshTabs, 400);
    }
    timer = setTimeout(refreshTabs, 400);
    return () => { disposed = true; clearTimeout(timer); };
  }, [tabs]);
  useEffect(() => {
    const surface = tabSurface.current;
    let disposed = false;
    let focusPending = !!activeTab;
    function applyLayout(app, bounds) {
      layoutQueue.current = layoutQueue.current
        .then(async () => {
          if (disposed) return;
          await api.layoutTab(app, bounds);
          if (!disposed && app) {
            const focused = await api.focusTab(app, focusPending);
            if (focused) focusPending = false;
          }
          if (!disposed && app && closeAfterLayout.current === app) {
            closeAfterLayout.current = null;
            await api.closeTab(app);
          }
        })
        .catch(message => {
          if (!disposed) setError(String(message));
        });
    }
    if (!activeTab || !surface) {
      applyLayout(null, null);
      return () => { disposed = true; };
    }
    let frame;
    function layout() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const rect = surface.getBoundingClientRect();
        const scale = window.devicePixelRatio;
        const top = Math.max(0, rect.top);
        const height = rect.top < 0 ? 0 : Math.max(0, Math.min(rect.bottom, window.innerHeight) - top);
        const bounds = [rect.left, top, rect.width, height].map(value => Math.round(value * scale));
        applyLayout(activeTab, bounds);
      });
    }
    const observer = new ResizeObserver(layout);
    observer.observe(surface);
    window.addEventListener("resize", layout);
    window.addEventListener("scroll", layout, true);
    layout();
    // A native editor may finish restoring its window after the first layout.
    const verifyPlacement = setInterval(layout, 650);
    return () => {
      disposed = true;
      observer.disconnect();
      cancelAnimationFrame(frame);
      clearInterval(verifyPlacement);
      window.removeEventListener("resize", layout);
      window.removeEventListener("scroll", layout, true);
    };
  }, [activeTab, settings.scale]);
  const workspace = settings.user || label("Espacio local", "Local workspace");
  function publishPreferences({ user, language, scale, theme }, initialize = false) {
    return api.publishPreferences({ user, language, scale: Number(scale), theme }, initialize);
  }

  async function openApplication(app, mode) {
    await publishPreferences(settings, true);
    return api.managePackage(app, "open", null, [settings.user, settings.language, settings.scale, settings.theme, mode]);
  }

  async function command(task) {
    setBusy(true);
    setError("");
    try { await task(); }
    catch (message) { setError(String(message)); }
    finally { setBusy(false); }
  }
  function submit(workflow, inputs) {
    if (busy || !connected) return;
    command(async () => {
      const result = await api.submit(workflow, inputs);
      setSelected(result[0].id);
      setPage("jobs");
      setNewFlow(null);
    });
  }

  function switchTab(app) {
    if (closeAfterLayout.current !== app) closeAfterLayout.current = null;
    setError("");
    setActiveTab(app);
  }

  function closeTab(app) {
    if (app === activeTab) {
      command(async () => {
        await layoutQueue.current;
        await api.closeTab(app);
      });
    } else {
      closeAfterLayout.current = app;
      switchTab(app);
    }
  }

  return <div className="server-frame">
    <header className="workspace-frame">
      <div className="workspace-tabs" role="group" aria-label={label("Pestañas del marco", "Workspace tabs")}>
        <button type="button" className="server-tab" aria-pressed={!activeTab} onClick={() => switchTab(null)}>
          <span className="server-tab-mark" aria-hidden="true">AC</span> ArtCraft Server
        </button>
        {tabs.map(app => <div className="workspace-editor-tab" key={app} data-active={app === activeTab}>
          <button type="button" aria-pressed={app === activeTab}
            onClick={() => switchTab(app)}>{applications[app][0]}</button>
          <button type="button" className="workspace-close" disabled={busy}
            aria-label={label(`Cerrar ${applications[app][0]}`, `Close ${applications[app][0]}`)}
            title={label(`Cerrar ${applications[app][0]}`, `Close ${applications[app][0]}`)}
            onClick={() => closeTab(app)}>×</button>
        </div>)}
      </div>
      {activeTab && <button type="button" className="workspace-detach" disabled={busy} onClick={() => command(async () => {
        await api.detachTab(activeTab);
        setTabs(current => current.filter(app => app !== activeTab));
        switchTab(null);
      })}>{label("Mover a una ventana", "Move to a window")}</button>}
    </header>
    {activeTab && error && <div className="workspace-error error-message" role="alert">{error}</div>}
    {activeTab && <div className="native-tab-surface" ref={tabSurface} role="region"
      aria-label={applications[activeTab][0]} />}
    {!activeTab && <EditorUpdates updates={snapshot?.editor_update ?? []} english={english} />}
    <div className="server-panel" hidden={!!activeTab}><div className="shell">
    <aside className="sidebar">
      <div className="brand"><span className="brand-mark"><i /><i /><i /><i /></span><div>ArtCraft<strong>Server</strong></div></div>
      <nav aria-label="Panel">
        {pages.map(([id, name, icon]) => <button key={id} className={page === id ? "current" : ""} aria-current={page === id ? "page" : undefined} onClick={() => { setPage(id); setError(""); }}><span aria-hidden="true">{icon}</span>{english ? englishPages[id] : name}</button>)}
      </nav>
      <div className="sidebar-footer">
        <div className="local-icon" aria-hidden="true">⬡</div>
        <div><strong>{workspace}</strong><small>{snapshot ? `Motor v${snapshot.version}` : "Windows x64"}</small></div>
      </div>
    </aside>
    <main>
      <header className="topbar"><div><span>{workspace}</span><span aria-hidden="true"> / </span><strong>{title}</strong></div><Status state={connection.state}>{connection.message}</Status></header>
      <div className="content">
        <div className="heading">
          <div><h1>{title}</h1>{!english && <p>{descriptions[page]}</p>}</div>
          {page === "jobs" && <button className="primary" disabled={!connected || busy} onClick={() => setNewFlow("word-pdf-report")}><span aria-hidden="true">＋</span> Nuevo trabajo</button>}
        </div>
        {!connected && connection.state === "failed" && <div className="connection panel"><div><strong>El motor local no responde</strong><p className="muted">{connection.error}</p></div><button className="primary" disabled={busy} onClick={() => command(async () => accept(await api.start()))}>{busy ? "Iniciando…" : "Iniciar motor"}</button></div>}
        {error && !newFlow && <div className="error-message top-error" role="alert">{error}</div>}
        {page === "jobs" && <>
          <LiveSummary jobs={jobs} />
          <JobsView jobs={jobs} selected={selected} onSelect={setSelected} busy={busy || !connected} changeJob={(job, retry) => command(() => api.changeJob(job.id, retry))} />
        </>}
        {page === "assistant" && <AssistantView connected={connected} scope={snapshot?.automation}
          onJob={id => { setSelected(id); setPage("jobs"); }} />}
        {page === "apps" && <ApplicationsView apps={apps} updates={snapshot?.editor_update ?? []} busy={busy || !connected} packageTask={packageTask} manage={(app, operation, format, version) => command(async () => {
            if (operation === "open") {
              if (settings.open === "window") { await openApplication(app, "window"); return; }
              if (!tabs.includes(app)) await openApplication(app, "tab");
              setTabs(current => current.includes(app) ? current : [...current, app]);
              switchTab(app);
              return;
            }
            if (operation === "update" || operation === "install") {
              const local = version.includes("+local.");
              if (operation === "update") {
                const result = await api.managePackage(app, operation, format, null, version);
                if (result.needs_source) {
                  const source = await api.choosePackageSource();
                  if (!source) return;
                  await api.managePackage(app, operation, format, null, version, source);
                }
                accept(await api.snapshot());
              } else {
                const source = local ? await api.choosePackageSource() : null;
                if (local && !source) return;
                setPackageTask(app);
                try { await api.managePackage(app, operation, format, null, version, source); }
                finally { setPackageTask(null); }
              }
              return;
            }
            setPackageTask(app);
            try { await api.managePackage(app, operation, format); }
            finally { setPackageTask(null); }
          })} />}
        {page === "settings" && <SettingsView settings={settings} apply={async value => {
          await publishPreferences(value);
          saveSettings(value);
          setSettings(value);
        }} />}
        {page === "flows" && <FlowsView connected={connected && !busy} begin={setNewFlow} />}
        {page === "diagnostics" && <MaintenanceView
          snapshot={snapshot} connection={connection} connected={connected}
          lastSync={lastSync} busy={busy} command={command}
        />}
      </div>
      <footer className="main-footer"><span>ArtCraft Server</span><span>{connected ? "Actualización automática" : "Seguimiento en espera"}</span></footer>
    </main>
    </div></div>
    {newFlow && <NewJob initial={newFlow} close={() => setNewFlow(null)} busy={busy} apps={apps} error={error} submit={submit} />}
  </div>;
}

createRoot(document.getElementById("root")).render(<Desktop />);
