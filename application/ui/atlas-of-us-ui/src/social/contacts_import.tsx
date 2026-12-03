import { useEffect, useRef, useState, type CSSProperties, type DragEvent } from 'react';
import { AtlasError } from '../shared_components/atlas-error';
import { Checkbox } from '../shared_components/checkbox';
import { FileUpload } from '../shared_components/file_upload';
import { Thinking } from '../shared_components/thinking';
import { checkName, confirmImport, discardImport, getImport, importContacts, KINDS, MAX_EXPORT_MB, type Candidate, type Import, type Imported, type LinkKind } from './api';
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

  if (error && !state) return <div style={narrow}><AtlasError message={error} /></div>;
  if (!state) return <div style={narrow}><Thinking label="Looking for your import" /></div>;

  if (added) {
    return (
      <section className="comic-panel" style={{ ...styles.panel, ...narrow }}>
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
      <section className="comic-panel" style={{ ...styles.panel, ...narrow }}>
        {slow ? <p style={styles.text}>This is taking longer than usual. Check back in a bit.</p> : <Thinking label={`Reading ${state.file_name ?? 'your contacts'}`} />}
      </section>
    );
  }

  if (state.status === 'ready') return <Review state={state} onAdded={setAdded} onDiscarded={() => setState(NONE)} />;

  return (
    <section className="comic-panel" style={{ ...styles.panel, ...narrow }}>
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

//every step but the review keeps to a column; the review spreads out with its pools beside the people
const narrow: CSSProperties = { maxWidth: 820, margin: '0 auto' };

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

//whether the name someone would be added under still needs checking. The export's own two-part name passes while it's
//unchanged
const needsCheck = (c: Candidate, choice: Choice) => {
  const name = choice.name.trim();
  return checkName(name, c.full_name && name === c.name);
};

//whether someone's added, the name they're added under, and each link drawn to them, such as friend and colleague
interface Choice {
  added: boolean;
  name: string;
  links: LinkKind[]; //none for not sure yet
}

//a pool of people by how you know them, with none for not sure yet. Someone can be in several, and dropping them in
//not sure yet takes them out of the rest
type Pool = LinkKind | '';

const POOLS: { link: Pool; label: string }[] = [
  { link: '', label: 'Not sure yet' },
  ...KINDS.map(({ kind, plural }) => ({ link: kind, label: plural[0].toUpperCase() + plural.slice(1) })),
];

//everyone, those to check, those guessed as a kind, those with no guess, those already yours, or those ticked into a
//pool
type Filter = 'all' | 'check' | LinkKind | 'none' | 'existing' | `in:${Pool}`;

//a hand-drawn grip, to drag someone by
function Grip() {
  return (
    <svg viewBox="0 0 12 20" width={12} height={20} aria-hidden>
      {[4, 10, 16].flatMap((y) => [3, 9].map((x) => <circle key={`${x}-${y}`} cx={x} cy={y} r={1.8} fill="currentColor" />))}
    </svg>
  );
}

function Review({ state, onAdded, onDiscarded }: { state: Import; onAdded: (added: Imported) => void; onDiscarded: () => void }) {
  const [choices, setChoices] = useState<Map<number, Choice>>(
    () => new Map(state.contacts.map((c) => [c.index, { added: !c.existing, name: c.name, links: known(c.suggestion ? [c.suggestion.kind] : []) }])),
  );
  const [positions, setPositions] = useState(state.positions.length > 0);
  const [filter, setFilter] = useState<Filter>('all');
  const [checking, setChecking] = useState<Set<number>>(new Set()); //who the name check showed when it was opened
  const [query, setQuery] = useState('');
  const [shown, setShown] = useState(PAGE);
  const [busy, setBusy] = useState<'adding' | 'discarding'>();
  const [error, setError] = useState<string>();
  const [dragged, setDragged] = useState<number[]>(); //who's being dragged into a pool
  const dragging = !!dragged;
  const [over, setOver] = useState<Pool>(); //the pool being dragged over

  const choose = (index: number, change: Partial<Choice>) => setChoices((c) => new Map(c).set(index, { ...c.get(index)!, ...change }));
  //flagged when the export was read, or ticked under a name that fails the check now
  const toCheck = (c: Candidate) => c.check_name || (choices.get(c.index)!.added && needsCheck(c, choices.get(c.index)!));
  //the name check lists who needs it as it's opened, so someone stays in the list while their name is fixed
  const show = (f: Filter) => {
    if (f === 'check') setChecking(new Set(state.contacts.filter(toCheck).map((c) => c.index)));
    setFilter(f);
    setShown(PAGE);
  };
  const inFilter = (c: Candidate) => {
    if (filter === 'all') return true;
    if (filter === 'check') return checking.has(c.index);
    if (filter === 'none') return !c.suggestion && !c.existing;
    if (filter === 'existing') return !!c.existing;
    if (filter.startsWith('in:')) return choices.get(c.index)!.added && inPool(choices.get(c.index)!, filter.slice(3) as Pool);
    return c.suggestion?.kind === filter;
  };
  const matches = (c: Candidate) =>
    inFilter(c)
    && (!query.trim() || `${choices.get(c.index)!.name} ${c.name} ${c.organization ?? ''}`.toLowerCase().includes(query.trim().toLowerCase()));
  const listed = state.contacts.filter(matches);
  const chosen = state.contacts.filter((c) => choices.get(c.index)?.added);
  const tickAll = (on: boolean) => setChoices((c) => {
    const next = new Map(c);
    for (const l of listed) next.set(l.index, { ...next.get(l.index)!, added: on });
    return next;
  });
  //puts everyone dragged, or picked, into a pool
  const move = (indices: number[], pool: Pool) => setChoices((c) => {
    const next = new Map(c);
    for (const i of indices) {
      const choice = next.get(i)!;
      next.set(i, { ...choice, links: pool === '' ? [] : choice.links.includes(pool) ? choice.links : [...choice.links, pool] });
    }
    return next;
  });
  //takes everyone listed out of a pool
  const takeOut = (pool: LinkKind) => setChoices((c) => {
    const next = new Map(c);
    for (const l of listed) next.set(l.index, { ...next.get(l.index)!, links: next.get(l.index)!.links.filter((k) => k !== pool) });
    return next;
  });
  const pooled = filter.startsWith('in:') && filter !== 'in:' ? (filter.slice(3) as LinkKind) : undefined;
  const drag = (indices: number[], label: string) => (e: DragEvent) => {
    e.dataTransfer.setData('text/plain', label);
    e.dataTransfer.effectAllowed = 'move';
    setDragged(indices);
  };
  const dragEnd = () => {
    setDragged(undefined);
    setOver(undefined);
  };

  const filters: [Filter, string, number][] = [
    ['all', 'Everyone', state.contacts.length],
    ['check', 'Check their name', state.contacts.filter(toCheck).length],
    ...KINDS.map(({ kind, plural }): [Filter, string, number] => [kind, `Looks like ${plural}`, state.contacts.filter((c) => c.suggestion?.kind === kind).length]),
    ['none', 'No guess', state.contacts.filter((c) => !c.suggestion && !c.existing).length],
    ['existing', 'Already yours', state.contacts.filter((c) => c.existing).length],
  ];

  const linked = chosen.reduce((n, c) => n + known(choices.get(c.index)!.links).length, 0);
  const unchecked = chosen.filter((c) => needsCheck(c, choices.get(c.index)!)).length;
  const add = () => {
    setBusy('adding');
    setError(undefined);
    confirmImport(chosen.map((c) => {
      const { name, links } = choices.get(c.index)!;
      return { index: c.index, name: name.trim(), kinds: known(links), closeness: null };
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
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 20, alignItems: 'flex-start' }}>
      <div style={{ ...styles.column, gap: 16, flex: '3 1 480px', minWidth: 0 }}>
        <p style={styles.text}>
          I found {count(state.contacts.length, 'person', 'people')} in <strong>{state.file_name ?? 'your export'}</strong>. Untick anyone
          you don't want, and drag people into the pools on the right for how you know them: one by their card, or the whole list
          at once. The name you add someone under is the name everyone who knows them sees, until they join the Atlas, so give a
          full name where you can.
        </p>
        {state.positions.length > 0 && (
          <section className="comic-panel" style={styles.panel}>
            <Checkbox checked={positions} onChange={setPositions} label={`Add your own ${count(state.positions.length, 'job')} from LinkedIn`} disabled={!!busy} />
            <p style={styles.small}>{state.positions.map((p) => (p.title ? `${p.title} at ${p.organization}` : p.organization)).join(' · ')}</p>
          </section>
        )}
        <div style={styles.row}>
          {filters.filter(([, , n]) => n > 0).map(([f, label, n]) => (
            <button key={f} className="comic-lift" style={{ ...styles.secondary, fontSize: 16, ...(filter === f ? lit : {}) }}
              aria-pressed={filter === f} onClick={() => show(f)}>
              {label} · {n}
            </button>
          ))}
        </div>
        <div style={styles.row}>
          <input style={{ ...styles.input, flex: '1 1 200px' }} value={query} placeholder="Find someone…" onChange={(e) => { setQuery(e.target.value); setShown(PAGE); }} />
          <button style={styles.link} onClick={() => tickAll(true)}>tick these {listed.length}</button>
          <button style={styles.link} onClick={() => tickAll(false)}>untick these</button>
          {pooled && listed.length > 0 && (
            <button style={styles.link} onClick={() => takeOut(pooled)}>take these out of {POOLS.find((p) => p.link === pooled)!.label.toLowerCase()}</button>
          )}
          {listed.length > 0 && (
            <span
              draggable={!busy}
              onDragStart={drag(listed.map((c) => c.index), count(listed.length, 'person', 'people'))}
              onDragEnd={dragEnd}
              title="Drag into a pool on the right"
              className="comic-lift"
              style={{ ...styles.secondary, display: 'inline-flex', alignItems: 'center', gap: 8, fontSize: 16, cursor: busy ? 'default' : 'grab' }}
            >
              <Grip /> Drag all {listed.length}
            </span>
          )}
        </div>
        <ul style={{ ...styles.list, gap: 8 }}>
          {listed.slice(0, shown).map((c) => (
            <Row key={c.index} candidate={c} choice={choices.get(c.index)!} disabled={!!busy} onChange={(change) => choose(c.index, change)}
              onDragStart={drag([c.index], choices.get(c.index)!.name || c.name)} onDragEnd={dragEnd} />
          ))}
        </ul>
        {listed.length > shown && (
          <button className="comic-lift" style={styles.secondary} onClick={() => setShown((s) => s + PAGE)}>Show {Math.min(PAGE, listed.length - shown)} more</button>
        )}
      </div>
      <aside
        className="comic-panel"
        style={{ ...styles.panel, flex: '1 1 240px', minWidth: 0, position: 'sticky', top: 16, maxHeight: 'calc(100vh - 32px)', overflowY: 'auto', gap: 10 }}
      >
        <h2 style={styles.subheading}>How you know them</h2>
        <p style={styles.small}>Drop people on a pool, and on another to add a second link. Click one to see who's in it.</p>
        {POOLS.map(({ link, label }) => {
          const n = chosen.filter((c) => inPool(choices.get(c.index)!, link)).length;
          return (
            <button
              key={link || 'unsure'}
              className="comic-lift"
              disabled={busy === 'adding'}
              style={{
                ...styles.secondary,
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                padding: '14px 16px',
                ...(dragging ? { borderStyle: 'dashed' } : {}),
                ...(over === link || filter === `in:${link}` ? lit : {}),
              }}
              aria-pressed={filter === `in:${link}`}
              onClick={() => show(filter === `in:${link}` ? 'all' : `in:${link}`)}
              onDragOver={(e) => {
                if (!dragging) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
                setOver(link);
              }}
              onDragLeave={() => setOver((o) => (o === link ? undefined : o))}
              onDrop={(e) => {
                e.preventDefault();
                if (dragged) move(dragged, link);
                dragEnd();
              }}
            >
              <span>{label}</span>
              <span>{n}</span>
            </button>
          );
        })}
        <div style={{ ...styles.column, gap: 8, marginTop: 8, paddingTop: 12, borderTop: '2px dashed var(--gunmetal-black)' }}>
          {busy === 'adding' ? (
            <Thinking label="Adding them to your people" />
          ) : (
            <>
              <button className="comic-lift" style={styles.primary} disabled={!!busy || unchecked > 0 || (chosen.length === 0 && !positions)} onClick={add}>
                Add {count(chosen.length, 'person', 'people')}
                {chosen.length > 0 && <span style={{ display: 'block', fontSize: 15 }}>with {count(linked, 'link')}</span>}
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
      </aside>
    </div>
  );
}

//only the kinds there are, as a guess can name one there no longer is
const known = (links: string[]) => links.filter((k): k is LinkKind => KINDS.some((x) => x.kind === k));

const inPool = (choice: Choice, pool: Pool) => (pool === '' ? known(choice.links).length === 0 : choice.links.includes(pool));

//a picked filter, or the pool being dragged over
const lit: CSSProperties = { background: 'var(--brown-red)', color: 'var(--ivory-white)' };

//someone in the export: whether they're added, the name they're added under, and how you know them. A name worth
//checking starts open to edit, and any other opens with "edit name"
function Row({ candidate: c, choice, disabled, onChange, onDragStart, onDragEnd }: {
  candidate: Candidate;
  choice: Choice;
  disabled: boolean;
  onChange: (change: Partial<Choice>) => void;
  onDragStart: (e: DragEvent) => void; //dragging them, by their card, into a pool
  onDragEnd: () => void;
}) {
  //open from the start for a name to check, and kept open while it's being fixed
  const [editing, setEditing] = useState(c.check_name || needsCheck(c, choice));
  const [opened, setOpened] = useState(false); //by "edit name", so the field takes focus
  const [grabbable, setGrabbable] = useState(true); //dragged from anywhere but the name field, so its text can be selected
  const work = [c.title, c.organization].filter(Boolean).join(' at ');
  return (
    <li
      className="comic-panel"
      draggable={!disabled && grabbable}
      onPointerDown={(e) => setGrabbable(!(e.target as Element).closest('input'))}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      title="Drag into a pool on the right"
      style={{ ...styles.panel, padding: '8px 14px', gap: 4, opacity: choice.added ? 1 : 0.55, cursor: disabled ? 'default' : 'grab' }}
    >
      <div style={styles.row}>
        <Checkbox checked={choice.added} onChange={(added) => onChange({ added })} label={choice.name || c.name} disabled={disabled} />
        {c.existing && <span style={styles.tag}>Already in your people</span>}
        {choice.added && needsCheck(c, choice) && <span style={styles.tag}>Check their name</span>}
        {work && <span style={styles.small}>{work}</span>}
        {choice.added && !editing && (
          <button style={styles.link} disabled={disabled} onClick={() => { setEditing(true); setOpened(true); }}>edit name</button>
        )}
        {choice.added && (
          <span role="group" aria-label={`How you know ${choice.name || c.name}`} style={{ ...styles.row, gap: 4, marginLeft: 'auto' }}>
            {KINDS.map(({ kind, label }) => {
              const on = choice.links.includes(kind);
              return (
                <button
                  key={kind}
                  aria-pressed={on}
                  disabled={disabled}
                  style={{ ...styles.tag, cursor: 'pointer', fontFamily: 'inherit', color: 'var(--gunmetal-black)', background: 'var(--ivory-white)', opacity: on ? 1 : 0.55, ...(on ? lit : {}) }}
                  onClick={() => onChange({ links: on ? choice.links.filter((k) => k !== kind) : [...choice.links, kind] })}
                >
                  {label}
                </button>
              );
            })}
          </span>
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
      {(c.hints.length > 0 || (choice.added && c.suggestion)) && (
        <p style={styles.small}>{[...c.hints, ...(choice.added && c.suggestion ? [`my guess, from ${c.suggestion.why}`] : [])].join(' · ')}</p>
      )}
    </li>
  );
}
