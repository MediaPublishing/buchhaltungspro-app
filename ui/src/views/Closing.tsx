import { ArrowRight, Circle, CircleAlert, CircleCheck, Info, Lock, PartyPopper } from 'lucide-react'
import { useEffect } from 'react'
import { useApp, useLoad } from '../app'
import { date, MONTHS, periodRange, plural } from '../fmt'
import type { Json } from '../host'
import { Button, Loading, Page, PeriodPicker } from '../ui'

const VIEW: Record<string, [string, Json?]> = { eingang: ['inbox'], bank: ['bank'], aufgaben: ['tasks'], buchungen: ['journal'], kasse: ['cash'], anlagen: ['assets'] }
/** Alles andere ist eine Auswertung, welche genau, sagt der Rechenkern je Land */
const ziel = (view: string): [string, Json?] => VIEW[view] ?? ['reports', { id: view }]

/** Führt Punkt für Punkt durch den Abschluss eines Monats */
export function Closing() {
  const { period, setPeriod, go, land } = useApp()
  useEffect(() => { if (period.mode !== 'month') setPeriod({ mode: 'month', year: period.year, idx: +periodRange(period).to.slice(5, 7) - 1 }) }, [period, setPeriod])
  const month = periodRange(period).to.slice(0, 7)
  const { data: d, error } = useLoad('closing', { month })
  const name = `${MONTHS[+month.slice(5) - 1]} ${month.slice(0, 4)}`
  const done = d?.items.filter((x: Json) => x.state !== 'offen').length ?? 0
  return (
    <Page title="Monatsabschluss" sub={d ? (d.locked ? `${name} ist festgeschrieben` : d.open ? `${plural(d.open, 'Punkt', 'Punkte')} noch offen` : `${name} ist vollständig`) : undefined} actions={<PeriodPicker only={['month']} />}>
      {!d ? <Loading error={error} /> : <div className="closing">
        <div className="closing-bar" role="progressbar" aria-label="Erledigt" aria-valuemin={0} aria-valuemax={d.items.length} aria-valuenow={done}><i style={{ width: `${(done / d.items.length) * 100}%` }} /></div>
        <ul className="card">{d.items.map((x: Json) => { const [v, p] = ziel(x.view);return <li key={x.key} className={x.state}>{x.state === 'ok' ? <CircleCheck size={19} /> : x.state === 'offen' ? <CircleAlert size={19} /> : <Info size={19} />}<div><b>{x.title}</b>{x.detail && <small>{x.detail}</small>}</div>{x.state !== 'ok' && <Button kind={x.state === 'offen' ? 'plain' : 'ghost'} icon={<ArrowRight size={14} />} onClick={() => go(v, p)}>{x.state === 'offen' ? 'Erledigen' : 'Ansehen'}</Button>}</li> })}
          <li className={d.locked ? 'ok' : 'last'}>{d.locked ? <Lock size={19} /> : <Circle size={19} />}<div><b>{d.locked ? `Festgeschrieben bis ${date(d.locked_until)}` : 'Monat festschreiben'}</b><small>{d.locked ? 'Änderungen sind nur noch per Storno möglich.' : d.over ? 'Danach lässt sich nichts mehr still ändern. Das ist nicht umkehrbar.' : 'Der Monat läuft noch. Warte bis zum Monatsende.'}</small></div>{!d.locked && <Button kind={d.open || !d.over ? 'plain' : 'primary'} icon={<Lock size={14} />} disabled={!d.over} onClick={() => go('journal', { lock: true })}>Festschreiben</Button>}</li></ul>
        {d.locked && !d.open && <p className="ok-line"><PartyPopper size={17} />{name} ist fertig. <button type="button" className="link" onClick={() => go('export')}>Daten für {land.worte.den_berater} sichern</button></p>}
        {!d.locked && d.open > 0 && d.over && <p className="soft">Erledige erst die offenen Punkte. Belege mit einem Datum aus diesem Monat lassen sich nach dem Festschreiben nicht mehr buchen.</p>}
      </div>}
    </Page>
  )
}
