import React from "react";
import { createLibrary, defineComponent, Renderer } from "@openuidev/react-lang";
import { z } from "zod/v4";

export const states = {
  running: "En ejecución", queued: "En cola", completed: "Completado",
  failed: "Fallido", cancelled: "Cancelado",
};

export const applications = {
  wordcraft: ["WordCraft", "Documentos", "W"],
  gridcraft: ["GridCraft", "Hojas de cálculo", "G"],
  deckcraft: ["DeckCraft", "Presentaciones", "D"],
  pdfcraft: ["PdfCraft", "Archivos PDF", "P"],
  notecraft: ["NoteCraft", "Cuadernos", "N"],
};

export const workflows = [
  { id: "word-pdf-report", name: "WordCraft → PdfCraft", input: "Documento DOCX", extension: "docx", output: "PDF e informe de páginas", apps: ["wordcraft", "pdfcraft"] },
  { id: "word-to-pdf", name: "Convertir documento a PDF", input: "Documento DOCX", extension: "docx", output: "PDF", apps: ["wordcraft"] },
  { id: "grid-csv-to-xlsx", name: "Convertir CSV a XLSX", input: "Hoja CSV", extension: "csv", output: "Libro XLSX", apps: ["gridcraft"] },
  { id: "deck-inspect", name: "Inspeccionar presentación", input: "Presentación PPTX", extension: "pptx", output: "Informe JSON", apps: ["deckcraft"] },
  { id: "pdf-inspect", name: "Inspeccionar PDF", input: "Archivo PDF", extension: "pdf", output: "Informe JSON", apps: ["pdfcraft"] },
  { id: "note-tree", name: "Inventariar cuadernos", input: "Carpeta de cuadernos", directory: true, output: "Árbol de páginas", apps: ["notecraft"] },
];

export function AppMark({ name }) {
  return <span className={"app-mark " + name} aria-hidden="true">{applications[name]?.[2] ?? "A"}</span>;
}

export function Status({ state, children }) {
  return <span className={"status " + state}><i />{children ?? states[state]}</span>;
}

export function basename(path = "") {
  return path.split(/[\\/]/).at(-1);
}

const QueueSummary = defineComponent({
  name: "QueueSummary",
  description: "Totales de la cola local mostrada en el panel.",
  props: z.object({
    running: z.number(), queued: z.number(), completed: z.number(), failed: z.number(),
  }),
  component: ({ props }) => {
    const cards = [
      ["En ejecución", "running"], ["En cola", "queued"], ["Completados", "completed"], ["Fallidos", "failed"],
    ];
    return <div className="metrics" data-testid="openui-summary">
      {cards.map(([label, state]) =>
        <div className="metric panel" key={state}>
          <span className={"metric-marker " + state} />
          <span>{label}</span>
          <strong>{props[state]}</strong>
        </div>)}
    </div>;
  },
});
const library = createLibrary({ components: [QueueSummary], root: "QueueSummary" });

export function LiveSummary({ jobs }) {
  const keys = ["running", "queued", "completed", "failed"];
  const counts = keys.map(state => jobs.filter(job => job.state === state).length);
  return <Renderer library={library} response={`root = QueueSummary(${counts.join(",")})`} isStreaming={false} />;
}
