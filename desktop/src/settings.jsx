import React, { useState } from "react";

const storageKey = "artcraft.settings";
const sharedScales = [100, 125, 150, 175, 200];
export const defaults = { user: "", language: "es", scale: "100", theme: "system", open: "window" };

export function readSettings() {
  try {
    const settings = { ...defaults, ...JSON.parse(localStorage.getItem(storageKey)) };
    const requested = Number(settings.scale);
    const nearest = sharedScales.reduce((best, scale) =>
      Math.abs(scale - requested) < Math.abs(best - requested) ? scale : best);
    return { ...settings, scale: String(nearest) };
  }
  catch { return defaults; }
}

export function saveSettings(settings) {
  localStorage.setItem(storageKey, JSON.stringify(settings));
}

export function SettingsView({ settings, apply }) {
  const [draft, setDraft] = useState(settings);
  const [message, setMessage] = useState("");
  const english = settings.language === "en";
  const label = (es, en) => english ? en : es;
  const change = (key, value) => {
    setDraft({ ...draft, [key]: value });
    setMessage(current => current === "saving" ? current : "");
  };
  function select(key, name, options) {
    return <label>{name}<select value={draft[key]} onChange={event => change(key, event.target.value)}>
      {options.map(([value, text]) => <option key={value} value={value}>{text}</option>)}
    </select></label>;
  }
  return <form className="panel settings-form" onSubmit={async event => {
    event.preventDefault();
    if (message === "saving") return;
    setMessage("saving");
    try { await apply({ ...draft, user: draft.user.trim() }); setMessage("saved"); }
    catch { setMessage("error"); }
  }}>
    <label>{label("Nombre de usuario", "User name")}<input value={draft.user} maxLength={80}
      onChange={event => change("user", event.target.value)} autoComplete="nickname" /></label>
    {select("language", label("Idioma de la interfaz", "Interface language"), [["es", "Español"], ["en", "English"]])}
    {select("scale", label("Escalado de la interfaz", "Interface scale"), sharedScales.map(n => [String(n), n + "%"]))}
    {select("theme", label("Tema de la interfaz", "Interface theme"), [["system", label("Sistema", "System")], ["light", label("Claro", "Light")], ["dark", label("Oscuro", "Dark")]])}
    {select("open", label("Abrir aplicaciones en", "Open applications in"), [["tab", label("Pestaña", "Tab")], ["window", label("Ventana", "Window")]])}
    <footer><button type="submit" className="primary" disabled={message === "saving"}>{label("Aplicar cambios", "Apply changes")}</button>
      <span role="status">{message === "saved" ? label("Ajustes guardados. Los editores compatibles los reciben en vivo.", "Settings saved. Compatible editors receive them live.") : message === "error" ? label("No se pudieron guardar los ajustes.", "Settings could not be saved.") : ""}</span>
    </footer>
  </form>;
}
