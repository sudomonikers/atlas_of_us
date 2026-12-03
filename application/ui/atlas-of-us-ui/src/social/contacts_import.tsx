import { useEffect, useRef, useState } from 'react';
import { AtlasError } from '../shared_components/atlas-error';
import { Checkbox } from '../shared_components/checkbox';
import { Select } from '../shared_components/select';
import { FileUpload } from '../shared_components/file_upload';
import { Thinking } from '../shared_components/thinking';
import { checkName, confirmImport, discardImport, getImport, importContacts, KINDS, LINK_OPTIONS, MAX_EXPORT_MB, type Candidate, type Import, type Imported, type LinkKind } from './api';
import { styles } from './styles';

//how often an export being read is checked on, and for how long before saying it's taking a while
const CHECK_EVERY = 4000;
const CHECK_FOR = 300_000;
//how many of the people found are shown at once
const PAGE = 100;

const NONE: Import = { status: 'none', file_name: null, source: null, contacts: [], positions: [] };

//importing contacts: upload an export, Atlas reads it for the people in it, and you change and confirm who goes into
//your people
export function ContactsImport({ onImported }: { onImported: () => void }) {
  const [state, setState] = useState<Import>();
  const [error, setError] = useState<string>();
  const [slow, setSlow] = useState(false);
  const [added, setAdded] = useState<Imported>();

  useEffect(() => {
    getImport().then(setState, (e: Error) => setError(e.message));
  }, []);

  //while it's being read, check on it until it's done or it's taking too long
  const reading = state?.status === 'reading';
  const started = useRef(0);
  useEffect(() => {
    if (!reading) return;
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
        Hand me an export of your contacts and I'll find everyone in it, fold duplicate cards together, and spot the people already in
        your people. From LinkedIn, I'll guess who you know through work. You'll see all of it before anything's added, and I'll point out names worth checking.
      </p>
      <ul style={{ ...styles.text, margin: 0, paddingLeft: 22 }}>
        <li><strong>LinkedIn:</strong> Settings, Data privacy, Get a copy of your data, then pick Connections (add Positions for your own jobs). Upload the .zip, or just Connections.csv.</li>
        <li><strong>iPhone or Mac:</strong> in Contacts, select all and Export vCard. You'll get a .vcf file.</li>
        <li><strong>Google or Android:</strong> contacts.google.com, Export, Google CSV.</li>
      </ul>
      {state.status === 'failed' && <p style={styles.note}>I couldn't read your last one just now. Try again?</p>}
      <FileUpload
        onUpload={async (file) => setState(await importContacts(file))}
        label="Upload my contacts"
        accept=".zip,.csv,.vcf,.vcard"
        maxMb={MAX_EXPORT_MB}
        hint={`A .zip, .csv or .vcf up to ${MAX_EXPORT_MB} MB`}
      />
    </section>
  );
}

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

//whether the name someone would be added under still needs checking. The export's own two-part name passes while it's
//unchanged
const needsCheck = (c: Candidate, choice: Choice) => {
  const name = choice.name.trim();
  return checkName(name, c.full_name && name === c.name);
};

//whether someone's added, the name they're added under, and the link drawn to them, as "type:kind", or empty for none
//yet
interface Choice {
  added: boolean;
  name: string;
  link: LinkKind | ''; //empty for none yet
}

type Filter = 'all' | 'check' | LinkKind | 'none' | 'existing';

function Review({ state, onAdded, onDiscarded }: { state: Import; onAdded: (added: Imported) => void; onDiscarded: () => void }) {
  const [choices, setChoices] = useState<Map<number, Choice>>(
    () => new Map(state.contacts.map((c) => [c.index, { added: !c.existing, name: c.name, link: c.suggestion?.kind ?? '' }])),
  );
  const [positions, setPositions] = useState(state.positions.length > 0);
  const [filter, setFilter] = useState<Filter>('all');
  const [checking, setChecking] = useState<Set<number>>(new Set()); //who the name check showed when it was opened
  const [query, setQuery] = useState('');
  const [shown, setShown] = useState(PAGE);
  const [busy, setBusy] = useState<'adding' | 'discarding'>();
  const [error, setError] = useState<string>();

  const choose = (index: number, change: Partial<Choice>) => setChoices((c) => new Map(c).set(index, { ...c.get(index)!, ...change }));
  //flagged when the export was read, or ticked under a name that fails the check now
  const toCheck = (c: Candidate) => c.check_name || (choices.get(c.index)!.added && needsCheck(c, choices.get(c.index)!));
  //the name check lists who needs it as it's opened, so someone stays in the list while their name is fixed
  const show = (f: Filter) => {
    if (f === 'check') setChecking(new Set(state.contacts.filter(toCheck).map((c) => c.index)));
    setFilter(f);
    setShown(PAGE);
  };
  const matches = (c: Candidate) =>
    (filter === 'all' || (filter === 'check' ? checking.has(c.index) : filter === 'none' ? !c.suggestion && !c.existing : filter === 'existing' ? !!c.existing : c.suggestion?.kind === filter))
    && (!query.trim() || `${choices.get(c.index)!.name} ${c.name} ${c.organization ?? ''}`.toLowerCase().includes(query.trim().toLowerCase()));
  const listed = state.contacts.filter(matches);
  const chosen = state.contacts.filter((c) => choices.get(c.index)?.added);
  const tickAll = (on: boolean) => setChoices((c) => {
    const next = new Map(c);
    for (const l of listed) next.set(l.index, { ...next.get(l.index)!, added: on });
    return next;
  });

  const filters: [Filter, string, number][] = [
    ['all', 'Everyone', state.contacts.length],
    ['check', 'Check their name', state.contacts.filter(toCheck).length],
    ...KINDS.map(({ kind, plural }): [Filter, string, number] => [kind, `Looks like ${plural}`, state.contacts.filter((c) => c.suggestion?.kind === kind).length]),
    ['none', 'No guess', state.contacts.filter((c) => !c.suggestion && !c.existing).length],
    ['existing', 'Already yours', state.contacts.filter((c) => c.existing).length],
  ];

  const unchecked = chosen.filter((c) => needsCheck(c, choices.get(c.index)!)).length;
  const add = () => {
    setBusy('adding');
    setError(undefined);
    confirmImport(chosen.map((c) => {
      const { name, link } = choices.get(c.index)!;
      return { index: c.index, name: name.trim(), kind: link || null, closeness: null };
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
        you don't want, and set how you know each one. The name you add someone under is the name
        everyone who knows them sees, until they join the Atlas, so give a full name where you can.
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
            aria-pressed={filter === f} onClick={() => show(f)}>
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
            <button className="comic-lift" style={styles.primary} disabled={!!busy || unchecked > 0 || (chosen.length === 0 && !positions)} onClick={add}>
              Add {count(chosen.length, 'person', 'people')}
            </button>
            <button className="comic-lift" style={styles.secondary} disabled={!!busy} onClick={discard}>Start over</button>
            {unchecked > 0 && (
              <span style={styles.small}>
                Give {count(unchecked, 'person', 'people')} a full name, or untick them, first.{' '}
                <button style={styles.link} onClick={() => show('check')}>show me</button>
              </span>
            )}
          </>
        )}
        {error && <AtlasError message={error} size={36} />}
      </div>
    </div>
  );
}

//someone in the export: whether they're added, the name they're added under, and how you know them. A name worth
//checking starts open to edit, and any other opens with "edit name"
function Row({ candidate: c, choice, disabled, onChange }: { candidate: Candidate; choice: Choice; disabled: boolean; onChange: (change: Partial<Choice>) => void }) {
  //open from the start for a name to check, and kept open while it's being fixed
  const [editing, setEditing] = useState(c.check_name || needsCheck(c, choice));
  const [opened, setOpened] = useState(false); //by "edit name", so the field takes focus
  const work = [c.title, c.organization].filter(Boolean).join(' at ');
  return (
    <li className="comic-panel" style={{ ...styles.panel, padding: '10px 16px', gap: 6, opacity: choice.added ? 1 : 0.55 }}>
      <div style={styles.row}>
        <Checkbox checked={choice.added} onChange={(added) => onChange({ added })} label={choice.name || c.name} disabled={disabled} />
        {c.existing && <span style={styles.tag}>Already in your people</span>}
        {choice.added && needsCheck(c, choice) && <span style={styles.tag}>Check their name</span>}
        {work && <span style={styles.small}>{work}</span>}
        {choice.added && !editing && (
          <button style={styles.link} disabled={disabled} onClick={() => { setEditing(true); setOpened(true); }}>edit name</button>
        )}
      </div>
      {choice.added && (editing || needsCheck(c, choice)) && (
        <label style={{ ...styles.label, flex: 'none' }}>
          Their full name
          <input
            style={styles.input}
            value={choice.name}
            disabled={disabled}
            autoFocus={opened}
            placeholder="Given and family name"
            onChange={(e) => onChange({ name: e.target.value })}
          />
          {choice.name.trim() !== c.name && <span style={styles.small}>saved as {c.name} in your export</span>}
        </label>
      )}
      {c.hints.length > 0 && <p style={styles.small}>{c.hints.join(' · ')}</p>}
      {choice.added && (
        <div style={styles.row}>
          <Select
            value={choice.link}
            options={[{ value: '' as const, label: 'Not sure yet' }, ...LINK_OPTIONS]}
            onChange={(link) => onChange({ link })}
            label={`How you know ${choice.name || c.name}`}
            disabled={disabled}
          />
          {c.suggestion && <span style={styles.small}>my guess, from {c.suggestion.why}</span>}
        </div>
      )}
    </li>
  );
}
