import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { AssistantView } from "./assistant";
import { api } from "./api";
import { LiveSummary, Status, applications, workflows } from "./design";
import { ApplicationsView, FlowsView, JobsView } from "./jobs";
import "./style.css";

const pages = [
  ["jobs", "Trabajos", "≡"],
  ["assistant", "Asistente", "✧"],
  ["apps", "Aplicaciones", "⊞"],
  ["flows", "Flujos", "⇥"],
  ["diagnostics", "Diagnóstico", "⊙"],
];

const descriptions = {
  assistant: "Prepara y revisa un flujo antes de enviarlo al motor.",
  jobs: "Consulta el avance y los resultados de tus ejecuciones locales.",
  apps: "Administra los paquetes x64 que utiliza el motor.",
  flows: "Elige qué procesar y el formato que quieres obtener.",
  diagnostics: "Consulta la conexión y el directorio de datos del motor.",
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
  const jobs = snapshot?.jobs ?? [];
  const apps = snapshot?.apps ?? [];
  const connected = connection.state === "completed";
  const title = pages.find(([id]) => id === page)[1];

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

  return <div className="shell">
    <aside className="sidebar">
      <div className="brand"><span className="brand-mark"><i /><i /><i /><i /></span><div>ArtCraft<strong>Server</strong></div></div>
      <nav aria-label="Panel">
        {pages.map(([id, name, icon]) => <button key={id} className={page === id ? "current" : ""} aria-current={page === id ? "page" : undefined} onClick={() => { setPage(id); setError(""); }}><span aria-hidden="true">{icon}</span>{name}</button>)}
      </nav>
      <div className="sidebar-footer">
        <div className="local-icon" aria-hidden="true">⬡</div>
        <div><strong>Espacio local</strong><small>{snapshot ? `Motor v${snapshot.version}` : "Windows x64"}</small></div>
      </div>
    </aside>
    <main>
      <header className="topbar"><div><span>Espacio local</span><span aria-hidden="true"> / </span><strong>{title}</strong></div><Status state={connection.state}>{connection.message}</Status></header>
      <div className="content">
        <div className="heading">
          <div><h1>{title}</h1><p>{descriptions[page]}</p></div>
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
        {page === "apps" && <ApplicationsView apps={apps} busy={busy || !connected} packageTask={packageTask} manage={(app, operation, format) => command(async () => {
            setPackageTask(app);
            try { await api.managePackage(app, operation, format); }
            finally { setPackageTask(null); }
          })} />}
        {page === "flows" && <FlowsView connected={connected && !busy} begin={setNewFlow} />}
        {page === "diagnostics" && <section className="panel diagnostics">
          <dl><dt>Conexión</dt><dd>{connection.message}</dd><dt>Versión del motor</dt><dd>{snapshot?.version ?? "—"}</dd><dt>Proceso del motor</dt><dd>{snapshot?.pid ?? "—"}</dd><dt>Directorio de datos</dt><dd className="mono">{snapshot?.root ?? "—"}</dd><dt>Última actualización</dt><dd>{lastSync?.toLocaleTimeString("es-MX") ?? "—"}</dd></dl>
        </section>}
      </div>
      <footer className="main-footer"><span>ArtCraft Server</span><span>{connected ? "Actualización automática" : "Seguimiento en espera"}</span></footer>
    </main>
    {newFlow && <NewJob initial={newFlow} close={() => setNewFlow(null)} busy={busy} apps={apps} error={error} submit={submit} />}
  </div>;
}

createRoot(document.getElementById("root")).render(<Desktop />);




