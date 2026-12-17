import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";

const zipFilter = [{ name: "Copia ArtCraft", extensions: ["zip"] }];

export const api = {
  propose: (prompt) => invoke("assistant_propose", { prompt }),
  scope: (readRoot) => invoke("assistant_scope", { readRoot }),
  preview: (input) => invoke("assistant_preview", { input }),
  execute: (previewId) => invoke("assistant_execute", { previewId }),
  chooseScope: () => open({ directory: true, multiple: false, title: "Autorizar carpeta de lectura" }),
  chooseDocx: () => open({ multiple: false, title: "Elegir documento", filters: [{ name: "DOCX", extensions: ["docx"] }] }),
  snapshot: () => invoke("snapshot"),
  start: () => invoke("start_engine"),
  maintenance: (action, path = null, confirm = false) => invoke("maintenance", { action, path, confirm }),
  chooseBackup: () => open({ multiple: false, title: "Elegir copia de seguridad", filters: zipFilter }),
  saveBackup: () => save({ defaultPath: "ArtCraft-Server-copia.zip", filters: zipFilter }),
  saveDiagnostics: () => save({ defaultPath: "ArtCraft-Server-diagnostico.json", filters: [{ name: "JSON", extensions: ["json"] }] }),
  managePackage: (app, operation, format) => invoke("manage_package", { app, operation, format }),
  submit: (workflow, inputs) => invoke("submit", { workflow, inputs }),
  changeJob: (id, retry) => invoke("change_job", { id, retry }),
  choose: (flow) => open({
    directory: flow.directory ?? false,
    multiple: true,
    title: "Elegir entradas de trabajo",
    filters: flow.extension ? [{ name: flow.extension.toUpperCase(), extensions: [flow.extension] }] : undefined,
  }),
};
