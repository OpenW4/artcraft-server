import React, { useState } from "react";
import { AppMark, Status, applications, basename, workflows } from "./design";

const filters = [
  ["all", "Todos"], ["active", "Activos"], ["completed", "Completados"], ["failed", "Fallidos"],
];

function flowName(id) {
  return workflows.find(flow => flow.id === id)?.name ?? id;
}

function JobDetail({ job, busy, changeJob }) {
  const [copied, setCopied] = useState("");
  async function copy(artifact) {
    try {
      await navigator.clipboard.writeText(artifact.path.replace(/^\\\\\?\\/, ""));
      setCopied(artifact.path);
    } catch {
      setCopied("error");
    }
  }
  if (!job) return <aside className="panel detail"><div className="panel-head"><h2>Detalle del trabajo</h2></div><div className="empty">Selecciona un trabajo para consultar sus pasos.</div></aside>;
  const canCancel = ["running", "queued"].includes(job.state) && !job.cancel_requested;
  const canRetry = ["failed", "cancelled"].includes(job.state);
  return <aside className="panel detail" data-testid="job-detail" data-job-id={job.id}>
    <div className="panel-head"><h2>Detalle del trabajo</h2><Status state={job.state} /></div>
    <div className="detail-content">
      <h3>{flowName(job.workflow)}</h3>
      <div className="mono muted">{job.id}</div>
      <div className="step-list">
        {job.steps.map((step, index) => {
          const done = job.artifacts.some(artifact => artifact.step === index + 1);
          const current = job.artifacts.length === index && job.state === "running";
          return <div className="step" key={index}>
            <AppMark name={step.operation.startsWith("word") ? "wordcraft" : step.operation.startsWith("grid") ? "gridcraft" : step.operation.startsWith("deck") ? "deckcraft" : step.operation.startsWith("pdf") ? "pdfcraft" : "notecraft"} />
            <div><strong>Paso {index + 1}</strong><small>Versión {step.version}</small></div>
            <span className={done ? "done-text" : "muted"}>{done ? "Listo" : current ? "En curso" : "Pendiente"}</span>
          </div>;
        })}
      </div>
      {job.error && <p className="error-message">{job.error}</p>}
      {job.artifacts.length > 0 && <div className="artifacts">
        <h4>Resultados confirmados</h4>
        {job.artifacts.map(artifact => <div className="artifact" key={artifact.step}>
          <div><strong>{basename(artifact.path)}</strong><small title={artifact.path}>{artifact.path}</small></div>
          <button className="quiet" onClick={() => copy(artifact)}>{copied === artifact.path ? "Copiada" : "Copiar ruta"}</button>
        </div>)}
        {copied === "error" && <p className="muted">La ruta se puede seleccionar y copiar manualmente.</p>}
      </div>}
      {(canRetry || canCancel) && <button className="secondary action" disabled={busy} onClick={() => changeJob(job, canRetry)}>{canRetry ? "Reintentar" : "Cancelar trabajo"}</button>}
      {job.cancel_requested && job.state === "running" && <p className="muted">Cancelación solicitada.</p>}
    </div>
  </aside>;
}

export function JobsView({ jobs, selected, onSelect, busy, changeJob }) {
  const [filter, setFilter] = useState("all");
  const visible = jobs.filter(job => filter === "all" || (filter === "active" ? ["queued", "running"].includes(job.state) : job.state === filter));
  const job = jobs.find(item => item.id === selected) ?? visible[0];
  return <div className="jobs-layout">
    <section className="panel queue-panel">
      <div className="panel-head"><h2>Cola de trabajos</h2><span className="muted">Últimos {jobs.length}</span></div>
      <div className="filters" aria-label="Filtrar trabajos">
        {filters.map(([id, label]) => <button key={id} aria-pressed={filter === id} onClick={() => setFilter(id)}>{label}</button>)}
      </div>
      {visible.length === 0 ? <div className="empty">No hay trabajos en esta vista.</div> :
        <div className="table-scroll"><table>
          <thead><tr><th>Trabajo</th><th>Estado</th><th>Pasos</th><th>Enviado</th></tr></thead>
          <tbody>{visible.map(item => <tr key={item.id} data-job-id={item.id} data-state={item.state} className={job?.id === item.id ? "selected" : ""}>
            <td><button className="job-name" onClick={() => onSelect(item.id)}>{flowName(item.workflow)}<small className="mono">{item.id}</small></button></td>
            <td><Status state={item.state} /></td>
            <td><div className="progress-cell"><progress max={item.steps.length} value={item.artifacts.length} aria-label="Pasos confirmados" /><small>{item.artifacts.length}/{item.steps.length}</small></div></td>
            <td className="date-cell">{new Intl.DateTimeFormat("es-MX", { hour: "2-digit", minute: "2-digit", hour12: false }).format(item.created_at * 1000)}</td>
          </tr>)}</tbody>
        </table></div>}
      {visible.length > 0 && <div className="table-foot">{visible.length} {visible.length === 1 ? "trabajo" : "trabajos"}</div>}
    </section>
    <JobDetail key={job?.id ?? "empty"} job={job} busy={busy} changeJob={changeJob} />
  </div>;
}

export function ApplicationsView({ apps, busy, manage, packageTask, updates }) {
  const [formats, setFormats] = useState({});
  return <div className="application-grid">{apps.map(app => {
    const [name, subtitle] = applications[app.app] ?? [app.app, ""];
    const current = app.managed_files_present;
    const operation = current && app.update_available ? "update" : "install";
    const local = app.catalog_version.includes("+local.");
    const format = local ? "zip" : formats[app.app] ?? app.managed?.format ?? "zip";
    const updating = updates.some(item => item.app === app.app && ["checking", "updating", "waiting"].includes(item.phase));
    return <section className="panel application" key={app.app}>
      <AppMark name={app.app} />
      <div><h2>{name}</h2><p className="muted">{subtitle}</p></div>
      <div className="app-info"><span>Versión del catálogo</span><b>{app.catalog_version}</b></div>
      <div className="app-info"><span>Versión activa</span><b>{current ? app.managed.version + " · " + (app.managed.format ?? "zip").toUpperCase() : "Pendiente"}</b></div>
      {app.detected_paths.length > 0 && <small className="muted">{app.detected_paths.length} rutas detectadas</small>}
      {(!current || app.update_available) && !local && <label className="package-choice">Formato
        <select aria-label={"Formato de " + name} disabled={busy} value={format}
          onChange={event => setFormats({ ...formats, [app.app]: event.target.value })}>
          <option value="zip">ZIP portátil</option><option value="msi">MSI administrado</option>
        </select>
      </label>}
      <div className="package-actions">
        {(!current || app.update_available) && <button className="secondary" disabled={busy || updating}
          onClick={() => manage(app.app, operation, format, app.catalog_version)}>{operation === "update" ? "Actualizar" : "Instalar"}</button>}
        {current && !app.update_available && <span className="status completed"><i />Al día</span>}
        {app.managed_files_present && <button disabled={busy} onClick={() => manage(app.app, "open", null)}>Abrir</button>}
        {app.rollback_available && <button className="quiet" disabled={busy} onClick={() => manage(app.app, "rollback", null)}>Revertir</button>}
        {packageTask === app.app && <small className="muted" role="status">Verificando paquete…</small>}
      </div>
    </section>;
  })}</div>;
}

export function FlowsView({ connected, begin }) {
  return <div className="application-grid">{workflows.map(flow => <section className="panel application" key={flow.id}>
    <div className="app-marks">{flow.apps.map(app => <AppMark key={app} name={app} />)}</div>
    <h2>{flow.name}</h2>
    <div className="app-info"><span>Entrada</span><b>{flow.input}</b></div>
    <div className="app-info"><span>Salida</span><b>{flow.output}</b></div>
    <button className="secondary" disabled={!connected} onClick={() => begin(flow.id)}>Usar flujo</button>
  </section>)}</div>;
}
