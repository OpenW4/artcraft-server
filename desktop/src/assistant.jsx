import React, { useState } from "react";
import { createLibrary, defineComponent, Renderer } from "@openuidev/react-lang";
import { z } from "zod/v4";
import { api } from "./api";
import { AppMark, basename } from "./design";

const Draft = defineComponent({
  name: "AssistantDraft",
  description: "Borrador de un flujo documental propuesto por el modelo.",
  props: z.object({ label: z.string(), summary: z.string(), model: z.string() }),
  component: ({ props }) => <section className="assistant-result" data-testid="assistant-draft">
    <span className="assistant-label">{props.model}</span>
    <h3>{props.label}</h3><p>{props.summary}</p>
  </section>,
});

const Preview = defineComponent({
  name: "ExecutionPreview",
  description: "Entrada autorizada, versiones y salida confirmadas por el motor.",
  props: z.object({ entry: z.string(), destination: z.string(), word: z.string(), pdf: z.string() }),
  component: ({ props }) => <section className="assistant-result" data-testid="assistant-preview">
    <span className="assistant-label">Validado por el motor</span>
    <h3>{props.entry}</h3>
    <div className="step-list">
      <div className="step"><AppMark name="wordcraft" /><div><strong>Convertir DOCX a PDF</strong><small>WordCraft {props.word}</small></div><span>document.pdf</span></div>
      <div className="step"><AppMark name="pdfcraft" /><div><strong>Inspeccionar el PDF</strong><small>PdfCraft {props.pdf}</small></div><span>pdf-report.json</span></div>
    </div>
    <p className="muted">Destino administrado</p>
    <code>{props.destination}</code>
  </section>,
});
const draftLibrary = createLibrary({ components: [Draft], root: "AssistantDraft" });
const previewLibrary = createLibrary({ components: [Preview], root: "ExecutionPreview" });

function openUi(name, values) {
  return "root = " + name + "(" + values.map(value => JSON.stringify(value)).join(", ") + ")";
}

export function AssistantView({ connected, scope, onJob }) {
  const [prompt, setPrompt] = useState("");
  const [source, setSource] = useState("");
  const [draft, setDraft] = useState(null);
  const [preview, setPreview] = useState(null);
  const [job, setJob] = useState(null);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const ready = connected && !busy;

  async function run(label, task) {
    setBusy(label);
    setError("");
    try { await task(); }
    catch (message) { setError(String(message)); }
    finally { setBusy(""); }
  }

  function prepare(event) {
    event.preventDefault();
    setPreview(null);
    setJob(null);
    setDraft(null);
    run("preparing", async () => setDraft(await api.propose(prompt)));
  }

  return <div className="assistant-layout">
    <section className="panel assistant-form">
      <div className="panel-head"><h2>Preparar una solicitud</h2></div>
      <form onSubmit={prepare}>
        <label>¿Qué quieres hacer?
          <textarea data-testid="assistant-prompt" value={prompt} onChange={event => setPrompt(event.target.value)} disabled={!!busy}
            rows={4} maxLength={1500} placeholder="Convierte mi documento Word a PDF e inspecciona el resultado." />
        </label>
        <p className="muted">El proveedor recibe el texto de esta solicitud. El documento se procesa en el motor local.</p>
        <button className="primary" disabled={!ready || !prompt.trim()}>{busy === "preparing" ? "Preparando…" : "Preparar borrador"}</button>
      </form>
      <div className="assistant-input">
        <label>Documento DOCX
          <input data-testid="assistant-input" value={source} onChange={event => { setSource(event.target.value); setPreview(null); setJob(null); }}
            disabled={!!busy} placeholder="Ruta absoluta del archivo" />
        </label>
        <button className="secondary" disabled={!ready} onClick={() => run("opening", async () => {
          const path = await api.chooseDocx();
          if (path) { setSource(path); setPreview(null); setJob(null); }
        })}>Elegir documento</button>
        <button className="secondary" disabled={!ready || !source.trim() || !scope?.read_root || draft?.workflow !== "word-pdf-report"}
          onClick={() => { setPreview(null); setJob(null); run("previewing", async () => setPreview(await api.preview(source.trim()))); }}>
          {busy === "previewing" ? "Comprobando…" : "Previsualizar"}
        </button>
      </div>
      {error && <p className="error-message" role="alert">{error}</p>}
    </section>
    <div className="assistant-side">
      <section className="panel assistant-preview">
        <div className="panel-head"><h2>Vista previa</h2></div>
        {!draft && <p className="empty">Prepara una solicitud para revisar el flujo propuesto.</p>}
        {draft && <Renderer library={draftLibrary} isStreaming={false} response={openUi("AssistantDraft", [
          draft.workflow === "word-pdf-report" ? "WordCraft → PdfCraft" : "Solicitud fuera de este flujo", draft.summary, draft.model,
        ])} />}
        {preview && <Renderer library={previewLibrary} isStreaming={false} response={openUi("ExecutionPreview", [
          basename(preview.input), preview.write_root, preview.steps[0].version, preview.steps[1].version,
        ])} />}
        {preview && <div className="assistant-actions">
          <button className="primary" disabled={!ready || !scope?.read_root} onClick={() => run("executing", async () => {
            const jobs = await api.execute(preview.id);
            setJob(jobs[0]);
            setPreview(null);
          })}>{busy === "executing" ? "Enviando…" : "Confirmar y ejecutar"}</button>
        </div>}
        {job && <div className="assistant-actions" data-testid="assistant-job" data-job-id={job.id}>
          <span className="muted">Enviado a la cola</span><button className="secondary" onClick={() => onJob(job.id)}>Ver trabajo</button>
        </div>}
      </section>
      <section className="panel assistant-scope">
        <div className="panel-head"><h2>Permisos del motor</h2></div>
        <div className="scope-content">
          <p className="muted">Carpeta de lectura autorizada</p>
          <code>{scope?.read_root ?? "Sin autorización"}</code>
          <div className="scope-actions">
            <button className="secondary" disabled={!ready} onClick={() => run("scope", async () => {
              const path = await api.chooseScope();
              if (path) { await api.scope(path); setPreview(null); }
            })}>{scope?.read_root ? "Cambiar carpeta" : "Autorizar carpeta"}</button>
            {scope?.read_root && <button className="quiet" disabled={!ready} onClick={() => run("scope", async () => {
              await api.scope(null);
              setPreview(null);
            })}>Revocar</button>}
          </div>
        </div>
      </section>
    </div>
  </div>;
}
