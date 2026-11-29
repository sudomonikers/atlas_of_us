import { useEffect, useRef, useState } from 'react';
import { canSpend, cost, refreshCredits, useCredits } from '../credits/api';
import { GetCredits } from '../credits/get_credits';
import { AtlasError } from '../shared_components/atlas-error';
import { Checkbox } from '../shared_components/checkbox';
import { FileUpload } from '../shared_components/file_upload';
import { Thinking } from '../shared_components/thinking';
import { confirmImport, discardImport, getImport, importContacts, KINDS, MAX_EXPORT_MB, TYPE_NAMES, type Candidate, type Import, type Imported, type LinkType } from './api';
import { styles } from './styles';

//how often an export being read is checked on, and for how long before saying it's taking a while
const CHECK_EVERY = 4000;
const CHECK_FOR = 300_000;
//how many of the people found are shown at once
const PAGE = 100;

const NONE: Import = { status: 'none', file_name: null, source: null, contacts: [], positions: [] };

//importing contacts: upload an export, Atlas reads it for the people in it and how you likely know each, and you change
//and confirm who goes into your people
export function ContactsImport({ onImported }: { onImported: () => void }) {
  const [state, setState] = useState<Import>();
  const [error, setError] = useState<string>();
  const [slow, setSlow] = useState(false);
  const [added, setAdded] = useState<Imported>();
  const credits = useCredits();

  useEffect(() => {
    getImport().then(setState, (e: Error) => setError(e.message));
  }, []);

  //while it's being read, check on it until it's done or it's taking too long. A failure gives the credit back, so
  //the balance is read again once it's done either way
  const reading = state?.status === 'reading';
  const started = useRef(0);
  useEffect(() => {
    if (!reading) {
      refreshCredits();
      return;
    }
    started.current = Date.now();
    const timer = setInterval(() => {
      if (Date.now() - started.current > CHECK_FOR) {
        setSlow(true);
        clearInterval(timer);
        return;
      }
      getImport().then(setState, () => {});
    }, CHECK_EVERY);
    return () => clearInterval(timer);
  }, [reading]);

  if (error && !state) return <AtlasError message={error} />;
  if (!state) return <Thinking label="Looking for your import" />;

  if (added) {
    return (
      <section className="comic-panel" style={styles.panel}>
        <h2 style={styles.heading}>Added</h2>
        <p style={styles.text}>
          {count(added.people, 'person', 'people')} {added.people === 1 ? 'is' : 'are'} in your people now, with {count(added.relationships, 'link')} and{' '}
          {count(added.jobs, 'job')} recorded.
        </p>
        <div style={styles.row}>
          <button className="comic-lift" style={styles.primary} onClick={onImported}>See your people</button>
          <button className="comic-lift" style={styles.secondary} onClick={() => { setAdded(undefined); setState(NONE); }}>Import another</button>
        </div>
      </section>
    );
  }

  if (state.status === 'reading') {
    return (
      <section className="comic-panel" style={styles.panel}>
        {slow ? <p style={styles.text}>This is taking longer than usual. Check back in a bit.</p> : <Thinking label={`Reading ${state.file_name ?? 'your contacts'}`} />}
      </section>
    );
  }

  if (state.status === 'ready') return <Review state={state} onAdded={setAdded} onDiscarded={() => setState(NONE)} />;

  return (
    <section className="comic-panel" style={styles.panel}>
      <h2 style={styles.heading}>Import your contacts</h2>
      <p style={styles.text}>
        Hand me an export of your contacts and I'll find everyone in it, fold duplicate cards together, and guess how you know each
        person. You'll see all of it before anything's added. Only you see what's on your cards.
      </p>
      <ul style={{ ...styles.text, margin: 0, paddingLeft: 22 }}>
        <li><strong>LinkedIn:</strong> Settings, Data privacy, Get a copy of your data, then pick Connections (add Positions for your own jobs). Upload the .zip, or just Connections.csv.</li>
        <li><strong>iPhone or Mac:</strong> in Contacts, select all and Export vCard. You'll get a .vcf file.</li>
        <li><strong>Google or Android:</strong> contacts.google.com, Export, Google CSV.</li>
      </ul>
      {state.status === 'failed' && <p style={styles.note}>I couldn't read your last one just now, and your credit is back. Try again?</p>}
      {canSpend(credits) ? (
        <FileUpload
          onUpload={async (file) => setState(await importContacts(file))}
          label={`Upload my contacts${cost(credits)}`}
          accept=".zip,.csv,.vcf,.vcard"
          maxMb={MAX_EXPORT_MB}
          hint={`A .zip, .csv or .vcf up to ${MAX_EXPORT_MB} MB`}
        />
      ) : (
        <GetCredits buttonStyle={styles.primary} />
      )}
    </section>
  );
}

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

//whether someone's added, and the link drawn to them, as "type:kind", or empty for none yet
interface Choice {
  added: boolean;
  link: string;
}

type Filter = 'all' | LinkType | 'none' | 'existing';

function Review({ state, onAdded, onDiscarded }: { state: Import; onAdded: (added: Imported) => void; onDiscarded: () => void }) {
  const [choices, setChoices] = useState<Map<number, Choice>>(
    () => new Map(state.contacts.map((c) => [c.index, { added: !c.existing, link: c.suggestion ? `${c.suggestion.type}:${c.suggestion.kind}` : '' }])),
  );
  const [positions, setPositions] = useState(state.positions.length > 0);
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  const [shown, setShown] = useState(PAGE);
  const [busy, setBusy] = useState<'adding' | 'discarding'>();
  const [error, setError] = useState<string>();

  const choose = (index: number, change: Partial<Choice>) => setChoices((c) => new Map(c).set(index, { ...c.get(index)!, ...change }));
  const matches = (c: Candidate) =>
    (filter === 'all' || (filter === 'none' ? !c.suggestion && !c.existing : filter === 'existing' ? !!c.existing : c.suggestion?.type === filter))
    && (!query.trim() || `${c.name} ${c.organization ?? ''}`.toLowerCase().includes(query.trim().toLowerCase()));
  const listed = state.contacts.filter(matches);
  const chosen = state.contacts.filter((c) => choices.get(c.index)?.added);
  const tickAll = (on: boolean) => setChoices((c) => {
    const next = new Map(c);
    for (const l of listed) next.set(l.index, { ...next.get(l.index)!, added: on });
    return next;
  });

  const filters: [Filter, string, number][] = [
    ['all', 'Everyone', state.contacts.length],
    ...(Object.keys(TYPE_NAMES) as LinkType[]).map((t): [Filter, string, number] => [t, `Looks like ${TYPE_NAMES[t].toLowerCase()}`, state.contacts.filter((c) => c.suggestion?.type === t).length]),
    ['none', 'No guess', state.contacts.filter((c) => !c.suggestion && !c.existing).length],
    ['existing', 'Already yours', state.contacts.filter((c) => c.existing).length],
  ];

  const add = () => {
    setBusy('adding');
    setError(undefined);
    confirmImport(chosen.map((c) => {
      const [type, kind] = choices.get(c.index)!.link.split(':');
      return { index: c.index, type: (type || null) as LinkType | null, kind: kind || null, closeness: null };
    }), positions).then(onAdded, (e: Error) => {
      setError(e.message);
      setBusy(undefined);
    });
  };
  const discard = () => {
    setBusy('discarding');
    discardImport().then(onDiscarded, (e: Error) => {
      setError(e.message);
      setBusy(undefined);
    });
  };

  return (
    <div style={{ ...styles.column, gap: 18 }}>
      <p style={styles.text}>
        I found {count(state.contacts.length, 'person', 'people')} in <strong>{state.file_name ?? 'your export'}</strong>. Untick anyone
        you don't want, and change how you know them where I guessed wrong.
      </p>
      {state.positions.length > 0 && (
        <section className="comic-panel" style={styles.panel}>
          <Checkbox checked={positions} onChange={setPositions} label={`Add your own ${count(state.positions.length, 'job')} from LinkedIn`} disabled={!!busy} />
          <p style={styles.small}>{state.positions.map((p) => (p.title ? `${p.title} at ${p.organization}` : p.organization)).join(' · ')}</p>
        </section>
      )}
      <div style={styles.row}>
        {filters.filter(([, , n]) => n > 0).map(([f, label, n]) => (
          <button key={f} className="comic-lift" style={{ ...styles.secondary, fontSize: 16, ...(filter === f ? { background: 'var(--brown-red)', color: 'var(--ivory-white)' } : {}) }}
            aria-pressed={filter === f} onClick={() => { setFilter(f); setShown(PAGE); }}>
            {label} · {n}
          </button>
        ))}
      </div>
      <div style={styles.row}>
        <input style={{ ...styles.input, flex: '1 1 200px' }} value={query} placeholder="Find someone…" onChange={(e) => { setQuery(e.target.value); setShown(PAGE); }} />
        <button style={styles.link} onClick={() => tickAll(true)}>tick these {listed.length}</button>
        <button style={styles.link} onClick={() => tickAll(false)}>untick these</button>
      </div>
      <ul style={{ ...styles.list, gap: 10 }}>
        {listed.slice(0, shown).map((c) => (
          <Row key={c.index} candidate={c} choice={choices.get(c.index)!} disabled={!!busy} onChange={(change) => choose(c.index, change)} />
        ))}
      </ul>
      {listed.length > shown && (
        <button className="comic-lift" style={styles.secondary} onClick={() => setShown((s) => s + PAGE)}>Show {Math.min(PAGE, listed.length - shown)} more</button>
      )}
      <div style={{ ...styles.panel, position: 'sticky', bottom: -48, flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center' }} className="comic-panel">
        {busy === 'adding' ? (
          <Thinking label="Adding them to your people" />
        ) : (
          <>
            <button className="comic-lift" style={styles.primary} disabled={!!busy || (chosen.length === 0 && !positions)} onClick={add}>
              Add {count(chosen.length, 'person', 'people')}
            </button>
            <button className="comic-lift" style={styles.secondary} disabled={!!busy} onClick={discard}>Start over</button>
          </>
        )}
        {error && <AtlasError message={error} size={36} />}
      </div>
    </div>
  );
}

function Row({ candidate: c, choice, disabled, onChange }: { candidate: Candidate; choice: Choice; disabled: boolean; onChange: (change: Partial<Choice>) => void }) {
  const work = [c.title, c.organization].filter(Boolean).join(' at ');
  return (
    <li className="comic-panel" style={{ ...styles.panel, padding: '10px 16px', gap: 6, opacity: choice.added ? 1 : 0.55 }}>
      <div style={styles.row}>
        <Checkbox checked={choice.added} onChange={(added) => onChange({ added })} label={c.name} disabled={disabled} />
        {c.existing && <span style={styles.tag}>Already in your people</span>}
        {work && <span style={styles.small}>{work}</span>}
      </div>
      {c.hints.length > 0 && <p style={styles.small}>{c.hints.join(' · ')}</p>}
      {choice.added && (
        <div style={styles.row}>
          <select style={styles.input} value={choice.link} disabled={disabled} aria-label={`How you know ${c.name}`} onChange={(e) => onChange({ link: e.target.value })}>
            <option value="">Not sure yet</option>
            {(Object.keys(KINDS) as LinkType[]).map((type) => (
              <optgroup key={type} label={TYPE_NAMES[type]}>
                {KINDS[type].map(([k, label]) => <option key={k} value={`${type}:${k}`}>{label}</option>)}
              </optgroup>
            ))}
          </select>
          {c.suggestion && <span style={styles.small}>my guess, from {c.suggestion.why}</span>}
        </div>
      )}
    </li>
  );
}
