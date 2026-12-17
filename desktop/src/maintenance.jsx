import React, { useState } from "react";
import { api } from "./api";

const storageStatus = { ok: "Correcto", missing: "Sin inicializar", corrupt: "Dañado", unavailable: "Inaccesible" };
const jobStates = { queued: "Pendientes", running: "En curso", completed: "Completados", failed: "Fallidos", cancelled: "Cancelados" };
const number = new Intl.NumberFormat("es-MX");

export function MaintenanceView({ snapshot, connection, connected, lastSync, busy, command }) {
  const [report, setReport] = useState(null);
  const [notice, setNotice] = useState("");
  const [archive, setArchive] = useState(null);
  const [verified, setVerified] = useState(null);

  function run(task) {
    setNotice("");
    command(task);
  }

  async function chooseRestore() {
    const path = await api.chooseBackup();
    if (!path) return;
    setArchive(path);
    setVerified(null);
    const result = await api.maintenance("verify", path);
    setVerified(result);
  }

  async function createBackup() {
    const path = await api.saveBackup();
    if (!path) return;
    const result = await api.maintenance("backup", path);
    setNotice(`Copia guardada. ${number.format(result.files)} archivos.`);
  }

  async function restoreBackup() {
    const { restored, previous } = await api.maintenance("restore", archive, true);
    setArchive(null);
    setVerified(null);
    const retained = previous ? ` Estado anterior conservado en ${previous}.` : "";
    setNotice(`Se restauraron ${number.format(restored.files)} archivos. Inicia el motor para recuperar la cola.${retained}`);
    setReport(null);
  }

  async function exportReport() {
    const path = await api.saveDiagnostics();
    if (!path) return;
    setReport(await api.maintenance("diagnostics", path));
    setNotice("Informe JSON guardado.");
  }

  return <>
    <section className="panel diagnostics">
      <dl>
        <dt>Conexión</dt><dd>{connection.message}</dd>
        <dt>Versión del motor</dt><dd>{snapshot?.version ?? "—"}</dd>
        <dt>Directorio de datos</dt><dd className="mono">{snapshot?.root ?? "—"}</dd>
        <dt>Última actualización</dt><dd>{lastSync?.toLocaleTimeString("es-MX") ?? "—"}</dd>
      </dl>
      <div className="maintenance-actions">
        <button className="secondary" disabled={busy} onClick={() => run(async () => setReport(await api.maintenance("diagnostics")))}>Comprobar estado</button>
        <button className="secondary" disabled={busy} onClick={() => run(exportReport)}>Exportar diagnóstico</button>
      </div>
      {report && <dl className="maintenance-report">
        <dt>Inventario</dt><dd>{storageStatus[report.inventory.status]}{report.inventory.data && ` · ${report.inventory.data.active} aplicaciones · ${report.inventory.data.missing_executables} con ejecutables ausentes`}</dd>
        <dt>Cola</dt><dd>{storageStatus[report.queue.status]}{report.queue.data && ` · ${Object.entries(jobStates).map(([state, label]) => `${label} ${report.queue.data[state] ?? 0}`).join(" · ")}`}</dd>
        <dt>Configuración de automatización</dt><dd>{report.automation.valid ? "Correcta" : "Inválida"}</dd>
      </dl>}
    </section>
    <section className="panel diagnostics">
      <h2>Copias y restauración</h2>
      <p className="muted">Detén el motor antes de crear o restaurar una copia. La cola retomará los trabajos desde el último paso guardado.</p>
      <div className="maintenance-actions">
        <button className="secondary" disabled={busy || !connected} onClick={() => run(() => api.maintenance("stop"))}>Detener motor</button>
        <button className="primary" disabled={busy || connected} onClick={() => run(createBackup)}>Crear copia</button>
        <button className="secondary" disabled={busy} onClick={() => run(chooseRestore)}>Elegir y verificar copia</button>
      </div>
      {archive && <dl className="maintenance-report">
        <dt>Archivo</dt><dd className="mono">{archive}</dd>
        {verified && <>
          <dt>Contenido verificado</dt><dd>{number.format(verified.files)} archivos</dd>
          <dt>Directorio original</dt><dd className="mono">{verified.source}</dd>
        </>}
      </dl>}
      {verified && <div className="maintenance-actions">
        <button className="primary" disabled={busy || connected} onClick={() => run(restoreBackup)}>Confirmar restauración</button>
        <button className="quiet" disabled={busy} onClick={() => { setArchive(null); setVerified(null); }}>Cancelar</button>
      </div>}
      {notice && <p role="status">{notice}</p>}
    </section>
  </>;
}
