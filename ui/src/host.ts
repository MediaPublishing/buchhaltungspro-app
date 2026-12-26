// Einzige Stelle, die weiß, worin die Oberfläche läuft: Mac oder Windows. Für den Browser
// würde nur diese Datei ausgetauscht, der Rest ruft immer `call`.
import { invoke } from '@tauri-apps/api/core'

export type Json = any
export interface OutFile { name: string; b64: string }

declare global {
  interface Window { __START__?: { view: string; theme: string; check: boolean; script: boolean; os?: string; github?: boolean } }
}
export const start = window.__START__ ?? { view: '', theme: '', check: false, script: false, github: false }

export const isMac = start.os !== 'windows'
document.documentElement.dataset.os = isMac ? 'macos' : 'windows'
export const DEVICE = isMac ? 'Mac' : 'PC'
export const SHOW_FILE = isMac ? 'Im Finder zeigen' : 'Im Explorer zeigen'
/** Befehlstaste auf dem Mac, Strg unter Windows. AltGr meldet sich dort als Strg mit Alt und zählt nicht. */
export const mod = (e: { metaKey: boolean; ctrlKey: boolean; altKey: boolean }) => (isMac ? e.metaKey : e.ctrlKey && !e.altKey)
/** Tastenkürzel in der Schreibweise des Systems */
export const keyLabel = (k: string) => (isMac ? k : k.replaceAll('⌘', 'Strg+').replaceAll('⌥', 'Alt+').replaceAll('↩', 'Enter').replaceAll('⌫', 'Rücktaste').replaceAll('⇥', 'Tab'))

let company = 0
export const setCompanyId = (id: number) => { company = id }
export const companyId = () => company

export const init = () => invoke<void>('init')
/** Die letzten Aufrufe für Fehlerberichte: nur ihr fester Name und ob sie geklappt haben, nie Inhalte */
const steps: { schritt: string; ok: boolean }[] = []
export const trail = () => steps.slice()
const note = (schritt: string, ok: boolean) => { if (['counts', 'vault.status', 'bootstrap', 'accounts'].includes(schritt) && ok) return; steps.push({ schritt, ok }); if (steps.length > 12) steps.shift() }
export const call = <T = Json>(method: string, params: Record<string, unknown> = {}) =>
  invoke<T>('api', { method, params: { company, ...params } }).then((r) => { note(method, true); return r }, (e) => { note(method, false); throw e })
/** Programmversion, System und die Stelle eines Absturzes beim letzten Mal */
export const diagnose = () => invoke<{ version: string; os_version: string; arch: string; database: number; crash: string }>('diagnose')
export const forgetCrash = () => invoke<void>('forget_crash')
/** Öffnet eine feste Seite im Browser: Webseite, Mitmachen, Issues oder Versionen. Welche es gibt, steht in src/links.rs. */
export const openPage = (page: string) => invoke<void>('open_page', { page })
export interface AiApp { app: string; to: string; note: string; steps: { text: string; line?: string }[] }
/** Programm, Argumente und je AI-App die Schritte zum Verbinden, siehe src/mcp.rs */
export const mcpSetup = () => invoke<{ program: string; args: string[]; steps: AiApp[] }>('mcp_setup')
/** Fragt den gewählten AI-Anbieter. Der Rechenkern lehnt ab, solange die Zustimmung fehlt. */
export const ki = <T = Json>(was: 'modelle' | 'kategorien' | 'tabelle' | 'chat', params: Record<string, unknown>) =>
  invoke<T>('ki', { was, params: { company, ...params } }).then((r) => { note(`ki.${was}`, true); return r }, (e) => { note(`ki.${was}`, false); throw e })
/** Legt den Schlüssel in den Schlüsselspeicher des Systems, leer entfernt ihn. Auslesen kann ihn die Oberfläche nicht. */
export const kiKey = (anbieter: string, schluessel: string) => invoke<boolean>('ki_schluessel', { anbieter, schluessel })
/** Anmeldung mit dem ChatGPT-Abo. Tokens bekommt die Oberfläche nie, nur diesen Stand. */
export interface AboStand { angemeldet: boolean; abgelaufen: boolean; nutzung?: boolean; email?: string }
export const aboStatus = () => invoke<AboStand>('abo_status')
/** Öffnet den Browser und wartet dort auf die Bestätigung, höchstens fünf Minuten */
export const aboAnmelden = () => invoke<AboStand>('abo_anmelden').then((r) => { note('abo.anmelden', true); return r }, (e) => { note('abo.anmelden', false); throw e })
/** Bricht das Warten auf den Browser ab, auch bei OpenRouter */
export const aboAbbrechen = () => invoke<void>('abo_abbrechen')
/** Liefert, ob OpenAI den Widerruf bestätigt hat. Auf diesem Gerät ist die Anmeldung danach in jedem Fall weg. */
export const aboAbmelden = () => invoke<boolean>('abo_abmelden')
/** Holt im Browser einen Schlüssel für OpenRouter, auf Wunsch mit einem Limit in US-Dollar */
export const openrouterVerbinden = (limit: number | null) => invoke<void>('openrouter_verbinden', { limit })
/** Stellt die Erweiterung für Claude zusammen und öffnet sie dort. `offen` ist falsch, wenn es keine Claude-App gibt. */
export const claudeErweiterung = () => invoke<{ datei: string; offen: boolean }>('claude_erweiterung')
export const KEYSTORE = isMac ? 'im Schlüsselbund deines Macs' : 'in der Anmeldeinformationsverwaltung von Windows'
export interface UpdateStatus { ready: boolean; why: string; version: string; consent: 'offen' | 'ja' | 'nein'; last: string }
export interface Found { version: string; current: string; notes: string }
export const updateStatus = () => invoke<UpdateStatus>('update_status')
/** Sucht eine neue Version. Mit `auto` nur nach einem Ja und höchstens einmal am Tag. */
export const checkUpdate = (auto: boolean) => invoke<Found | null>('update_check', { auto })
/** Spielt die gefundene Version ein und liefert den Pfad der Sicherung davor */
export const installUpdate = () => invoke<string>('update_install')
export const restartApp = () => invoke<void>('update_restart')
export const saveFile = (file: OutFile) => invoke<string | null>('save_file', { file })
export const saveFolder = (folder: string, files: OutFile[]) => invoke<string | null>('save_folder', { folder, files })
export const backup = () => invoke<string | null>('backup')
export const pickFolder = () => invoke<string | null>('pick_folder')
/** Lässt eine Sicherung wählen. `restore` spielt danach genau diese zurück. */
export const pickBackup = () => invoke<{ name: string; encrypted: boolean; created: string } | null>('pick_backup', { path: null })
export const restore = (pass: string) => invoke<string>('restore', { pass })
export const reveal = (path?: string) => invoke<void>('reveal', { path: path ?? null })
export const viewReady = () => invoke<void>('view_ready')
export const log = (text: string) => invoke<void>('script_log', { text })

export const toB64 = (f: Blob) => new Promise<string>((ok, bad) => {
  const r = new FileReader()
  r.onload = () => ok(String(r.result).split(',')[1] ?? '')
  r.onerror = () => bad('Die Datei konnte nicht gelesen werden.')
  r.readAsDataURL(f)
})
