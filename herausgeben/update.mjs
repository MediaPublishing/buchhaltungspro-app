// Macht aus den fertigen Programmen die Dateien für die Update-Suche: Mac-Paket, Unterschriften und latest.json.
// Lädt nichts hoch und legt keinen Schlüssel an. Die Pakete gehören danach in das Release mit derselben Version.
// Erst wenn sie dort liegen, ersetzt latest.json die alte Datei im Release „updates“. Nur dort sucht die App, siehe docs/ENTWICKLUNG.md.
//
//   TAURI_SIGNING_PRIVATE_KEY_PATH=… TAURI_SIGNING_PRIVATE_KEY_PASSWORD=… \
//   node herausgeben/update.mjs <neuer Ordner> <Buchhaltungspro.app> <Setup.exe oder -> <Downloadadresse> ["Was ist neu"]
//
// Die Downloadadresse ist zum Beispiel https://github.com/<Besitzer>/<Projekt>/releases/download/v0.3.0
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const [dir, app, setup, url, notes = ''] = process.argv.slice(2)
const stop = (t) => { console.error(`FEHLER ${t}`); process.exit(1) }
if (!url) stop('Aufruf: node herausgeben/update.mjs <neuer Ordner> <App oder -> <Setup.exe oder -> <Downloadadresse> ["Was ist neu"]')
if (existsSync(dir)) stop(`Den Ordner ${dir} gibt es schon. Bitte einen neuen nehmen.`)
if (!process.env.TAURI_SIGNING_PRIVATE_KEY_PATH) stop('TAURI_SIGNING_PRIVATE_KEY_PATH fehlt. Ohne Schlüssel gibt es kein Update.')
if (app === '-' && setup === '-') stop('Es fehlt mindestens ein Programm.')

const version = app === '-'
  ? JSON.parse(readFileSync(join(root, 'tauri.conf.json'), 'utf8')).version
  : execFileSync('/usr/bin/plutil', ['-extract', 'CFBundleShortVersionString', 'raw', '-o', '-', join(app, 'Contents/Info.plist')], { encoding: 'utf8' }).trim()
mkdirSync(dir, { recursive: true })

const platforms = {}
/** Die Version steht mit in der Unterschrift. So lässt sich keine alte Version als neue ausgeben. */
const add = (name, file) => {
  const path = resolve(dir, file)
  execFileSync(process.execPath, [join(root, 'ui/node_modules/@tauri-apps/cli/tauri.js'), 'signer', 'sign', '--app-version', version, path], {
    stdio: ['ignore', 'ignore', 'inherit'], env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? '' },
  })
  platforms[name] = { signature: readFileSync(`${path}.sig`, 'utf8').trim(), url: `${url.replace(/\/$/, '')}/${encodeURIComponent(file)}` }
  // Die Unterschrift steht in latest.json, einzeln braucht sie niemand
  rmSync(`${path}.sig`)
}
if (app !== '-') {
  const file = `Buchhaltungspro-${version}-mac.app.tar.gz`
  // Ohne die Begleitdateien „._…“, sie würden die Signatur der App brechen
  execFileSync('/usr/bin/tar', ['--no-xattrs', '--no-mac-metadata', '-czf', resolve(dir, file), '-C', dirname(resolve(app)), basename(app)], { env: { ...process.env, COPYFILE_DISABLE: '1' } })
  add('darwin-aarch64', file)
}
if (setup !== '-') {
  const file = `Buchhaltungspro-${version}-Setup.exe`
  copyFileSync(setup, resolve(dir, file))
  add('windows-x86_64', file)
}
writeFileSync(join(dir, 'latest.json'), JSON.stringify({ version, notes, pub_date: new Date().toISOString(), platforms }, null, 2) + '\n')
console.log(`OK     Version ${version} für ${Object.keys(platforms).join(' und ')} unterschrieben, nichts hochgeladen: ${resolve(dir)}. Zuerst die Pakete in das Release der Version, danach latest.json in das Release „updates“.`)
