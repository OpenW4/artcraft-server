import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export const api = {
  propose: (prompt) => invoke("assistant_propose", { prompt }),
  scope: (readRoot) => invoke("assistant_scope", { readRoot }),
  preview: (input) => invoke("assistant_preview", { input }),
  execute: (previewId) => invoke("assistant_execute", { previewId }),
  chooseScope: () => open({ directory: true, multiple: false, title: "Autorizar carpeta de lectura" }),
  chooseDocx: () => open({ multiple: false, title: "Elegir documento", filters: [{ name: "DOCX", extensions: ["docx"] }] }),
  snapshot: () => invoke("snapshot"),
  start: () => invoke("start_engine"),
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


