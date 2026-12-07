import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { CATEGORIES } from '../abilities/api';
import { DOMAINS } from '../personality/api';
import { LEVEL_NAMES } from '../skills/api';
import { BLOOM_NAMES } from '../topics/api';
import { replace } from '../router';
import { AtlasError } from '../shared_components/atlas-error';
import { BoardLayout, type BoardNode } from '../shared_components/board_layout';
import { GraphBoard, type BoardLink, type LinkKind } from '../shared_components/graph_board';
import { blue, brownRed, comic, gunmetal, ivory } from '../shared_components/palette';
import { Thinking } from '../shared_components/thinking';
import { WrittenReport } from '../shared_components/written_report';
import { WriteUpPanel } from '../shared_components/write_up_panel';
import { askForOverallSummary, getGraph, getOverallSummary, type GraphLink, type GraphNode, type OverallSummary, type Part, type Photo, type PersonGraph, type Profile } from './api';
import type { Tab } from './profile';

// The Overall view of a profile: their photos, Atlas's summary of the whole person, a card for each part of them that
// opens its tab, and the graph of everything they're linked to, whose nodes open the tab they're in.

const PARTS: { id: Part; label: string }[] = [
  { id: 'personality', label: 'Personality' },
  { id: 'abilities', label: 'Abilities' },
  { id: 'topics', label: 'Topics' },
  { id: 'skills', label: 'Skills' },
];

//the overall summary, its paragraphs in the order the tabs go in
export function OverallText({ summary }: { summary: OverallSummary }) {
  const sections = PARTS.flatMap((p) => summary.parts.filter((s) => s.key === p.id).map((s) => ({ key: s.key, label: p.label, text: s.text })));
  const lists = [
    { title: 'Strengths', items: summary.strengths },
    { title: 'Worth growing', items: summary.work_on },
    { title: 'Worth a try', items: summary.try_next },
  ];
  return <WrittenReport headline={summary.headline} overview={summary.overview} sections={sections} lists={lists} />;
}

export function OverallSection({ profile, mine, onOpen }: { profile: Profile; mine: boolean; onOpen: (tab: Tab) => void }) {
  return (
    <section style={styles.section} role="tabpanel">
      <PhotoStrip photos={profile.photos} mine={mine} />
      {mine ? (
        <WriteUpPanel
          get={getOverallSummary}
          ask={askForOverallSummary}
          render={(summary) => <OverallText summary={summary} />}
          words={{
            label: 'Your overall summary',
            finding: 'Finding your overall summary',
            writing: 'Putting the whole picture together',
            rewriting: 'Rewriting it with everything new',
            enough: "I've seen enough of you to write up how it all fits together.",
            notEnough: "Map yourself on at least two parts of the Atlas, like your personality and a skill, and I'll write up how it all fits together.",
            changed: "You've added to your map since I wrote this.",
          }}
        />
      ) : (
        profile.overall && (
          <div style={styles.panel} className="comic-panel">
            <OverallText summary={profile.overall} />
          </div>
        )
      )}
      <PartCards profile={profile} onOpen={onOpen} />
      <MapOfThem profile={profile} onOpen={onOpen} />
    </section>
  );
}

//how the strip lays photos out: each whole, at one height (or smaller, when it's wider than the row), with a gap between
const PHOTO_H = 260;
const PHOTO_BORDER = 6;
const PHOTO_GAP = 16;
const ADVANCE_MS = 8000; //how often the strip moves on by a photo by itself

//their photos, newest first, in one centered row as wide as the screen allows, each opening the Photos tab on itself.
//Only whole photos show: when they don't all fit, the row starts at one photo and shows as many as fit from there, the
//first coming round again after the last. The arrows (or a swipe) move it a photo at a time either way round, and
//every few seconds it moves on by itself, pausing while the pointer is over it. The owner is nudged to add some when
//they have none
function PhotoStrip({ photos, mine }: { photos: Photo[]; mine: boolean }) {
  const open = (id?: string) => replace(`${window.location.pathname}?tab=photos${id ? `&photo=${encodeURIComponent(id)}` : ''}`);
  const row = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(0); //the row's width
  const [shapes, setShapes] = useState<Record<string, number>>({}); //each photo's width over its height, once it's known
  const [first, setFirst] = useState(0); //the photo the row starts at
  const [paused, setPaused] = useState(false);
  const touchX = useRef<number>(undefined);

  useEffect(() => {
    const el = row.current;
    if (!el) return;
    const seen = new ResizeObserver(() => setRoom(el.clientWidth));
    seen.observe(el);
    return () => seen.disconnect();
  }, [photos.length]);
  //every photo's size up front, so what fits doesn't shift as the row moves
  useEffect(() => {
    for (const p of photos) {
      const img = new Image();
      img.onload = () => setShapes((all) => ({ ...all, [p.id]: img.naturalWidth / img.naturalHeight }));
      img.src = p.url;
    }
  }, [photos]);

  //as many whole photos from the first one as fit in the row, wrapping round to the start, each with the size it's
  //shown at. When they all fit, they show in order from the newest
  const n = photos.length;
  const [shown, at] = useMemo(() => {
    const lay = (start: number) => {
      const fit: { photo: Photo; w: number; h: number }[] = [];
      let used = -PHOTO_GAP;
      for (let i = 0; i < n; i++) {
        const photo = photos[(start + i) % n];
        const natural = PHOTO_H * (shapes[photo.id] ?? 0.75);
        const scale = Math.min(1, (room - PHOTO_BORDER) / natural);
        const w = natural * scale + PHOTO_BORDER;
        if (fit.length && used + PHOTO_GAP + w > room) break;
        fit.push({ photo, w: natural * scale, h: PHOTO_H * scale });
        used += PHOTO_GAP + w;
      }
      return fit;
    };
    const all = lay(0);
    return all.length === n ? ([all, 0] as const) : ([lay(first % n), first % n] as const);
  }, [photos, shapes, room, first, n]);
  const moves = shown.length < n; //some don't fit, so the row moves
  const step = (way: number) => moves && setFirst((at + way + n) % n);

  //moves on by a photo every few seconds. Starts over after any move
  useEffect(() => {
    if (paused || !moves) return;
    const next = setTimeout(() => setFirst((at + 1) % n), ADVANCE_MS);
    return () => clearTimeout(next);
  }, [at, moves, paused, n]);

  if (!photos.length) {
    return mine ? (
      <button className="comic-lift" style={styles.addPhotos} onClick={() => open()}>
        Add some photos of yourself ▶
      </button>
    ) : null;
  }
  return (
    <div
      style={styles.stripWrap}
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      onTouchStart={(e) => (touchX.current = e.touches[0].clientX)}
      onTouchEnd={(e) => {
        const dx = e.changedTouches[0].clientX - (touchX.current ?? 0);
        if (Math.abs(dx) > 40) step(dx < 0 ? 1 : -1);
      }}
    >
      <div ref={row} style={styles.stripRow}>
        {room > 0 &&
          shown.map(({ photo, w, h }) => (
            <button key={photo.id} className="comic-lift" style={styles.stripPhoto} aria-label={`Open photo ${photos.indexOf(photo) + 1}`} onClick={() => open(photo.id)}>
              <img src={photo.url} alt="" style={{ ...styles.stripImg, width: w, height: h }} />
            </button>
          ))}
      </div>
      {moves && (
        <button className="comic-lift" style={{ ...styles.stripArrow, left: 0 }} aria-label="Earlier photos" onClick={() => step(-1)}>
          ◀
        </button>
      )}
      {moves && (
        <button className="comic-lift" style={{ ...styles.stripArrow, right: 0 }} aria-label="More photos" onClick={() => step(1)}>
          ▶
        </button>
      )}
    </div>
  );
}

//the parts with a card, in the nav's order: their characteristics, then the parts the summary is written about
type Card = Part | 'characteristics';
const CARDS: { id: Card; label: string }[] = [{ id: 'characteristics', label: 'Characteristics' }, ...PARTS];

//one card for each part of them, with the gist of what's there, that opens its tab
function PartCards({ profile, onOpen }: { profile: Profile; onOpen: (tab: Tab) => void }) {
  const { personality, abilities, characteristics, topics, skills } = profile;
  const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  const highest = <T,>(items: T[], score: (t: T) => number) => [...items].sort((a, b) => score(b) - score(a));
  const cards: { id: Card; count: string; gist: string }[] = [
    {
      id: 'characteristics',
      count: count(characteristics.length, 'characteristic', 'characteristics'),
      gist: characteristics.length ? characteristics.slice(0, 3).map((c) => `${c.name}: ${c.value}`).join(', ') : 'None answered yet.',
    },
    {
      id: 'personality',
      count: count(personality.traits.length, 'trait measured', 'traits measured'),
      gist:
        personality.report?.headline ??
        (personality.traits.length
          ? `Stands out on ${highest(personality.traits, (t) => Math.abs(t.value - 0.5)).slice(0, 3).map((t) => t.name).join(', ')}.`
          : 'Nothing measured yet.'),
    },
    {
      id: 'abilities',
      count: count(abilities.placed.length, 'ability scored', 'abilities scored'),
      gist:
        abilities.summary?.headline ??
        (abilities.placed.length ? `Strongest at ${highest(abilities.placed, (a) => a.value).slice(0, 3).map((a) => a.name).join(', ')}.` : 'No tests taken yet.'),
    },
    {
      id: 'topics',
      count: count(topics.length, 'topic', 'topics'),
      gist: topics.length ? topics.slice(0, 3).map((t) => `${t.topic.name} (${BLOOM_NAMES[t.rank - 1]})`).join(', ') : 'No topics placed yet.',
    },
    {
      id: 'skills',
      count: count(skills.length, 'skill', 'skills'),
      gist: skills.length ? skills.slice(0, 3).map((s) => `${s.skill.name} (${LEVEL_NAMES[s.rank - 1]})`).join(', ') : 'No skills placed yet.',
    },
  ];
  return (
    <div style={styles.cards}>
      {cards.map((c) => (
        <button key={c.id} className="comic-lift" style={styles.card} onClick={() => onOpen(c.id)}>
          <span style={styles.cardTitle}>{CARDS.find((p) => p.id === c.id)!.label}</span>
          <span style={styles.cardCount}>{c.count}</span>
          <span style={styles.cardGist}>{c.gist}</span>
          <span style={styles.cardGo}>Open ▶</span>
        </button>
      ))}
    </div>
  );
}

//how the board draws each way things link
const KINDS: LinkKind[] = [
  { id: 'personality', label: 'Personality traits', line: 'solid', arrow: false, color: brownRed, length: 90 },
  { id: 'abilities', label: 'Abilities', line: 'solid', arrow: false, color: 'var(--cinnamon-wood)', length: 90 },
  { id: 'knowledge', label: 'Knowledge', line: 'solid', arrow: false, color: blue, length: 90 },
  { id: 'skills', label: 'Skills', line: 'solid', arrow: false, color: gunmetal, length: 90 },
  { id: 'conditions', label: 'Conditions and impairments', line: 'dashed', arrow: false, color: gunmetal, length: 90 },
  { id: 'takes_trait', label: 'Skill takes trait', line: 'solid', arrow: true, color: brownRed, length: 160, loose: true },
  { id: 'takes_ability', label: 'Skill takes ability', line: 'solid', arrow: true, color: 'var(--cinnamon-wood)', length: 160, loose: true },
  { id: 'takes_topic', label: 'Skill takes knowledge', line: 'solid', arrow: true, color: blue, length: 160, loose: true },
  { id: 'takes_skill', label: 'Skill takes skill', line: 'dashed', arrow: true, color: 'var(--cinnamon-wood)', length: 140, loose: true },
  { id: 'affects', label: 'Can affect', line: 'dotted', arrow: true, color: brownRed, length: 160, loose: true },
];

//the branch of the tree a thing is on, which the line to it is drawn as
const BRANCH: Record<Shown['kind'], string> = {
  person: 'personality',
  domain: 'personality',
  trait: 'personality',
  area: 'abilities',
  ability: 'abilities',
  condition: 'conditions',
  impairment: 'conditions',
  topic: 'knowledge',
  skill: 'skills',
  group: 'skills',
};
const GROUP_BRANCH: Record<string, string> = { 'group:conditions': 'conditions', 'group:topics': 'knowledge', 'group:skills': 'skills' };

//the hubs things that hang straight off the person are gathered under, so the board is a tree of clusters
const GROUPS: { id: string; label: string; of: GraphNode['kind'][]; part: Part }[] = [
  { id: 'group:conditions', label: 'Conditions and impairments', of: ['condition', 'impairment'], part: 'abilities' },
  { id: 'group:topics', label: 'Topics', of: ['topic'], part: 'topics' },
  { id: 'group:skills', label: 'Skills', of: ['skill'], part: 'skills' },
];

//a thing on the board: one the api sent, or one of the hubs
type Shown = Omit<GraphNode, 'kind'> & { kind: GraphNode['kind'] | 'group'; part?: Part };

//how each kind of thing looks on the board, what it's called, and the tab it opens
const LOOKS: Record<Shown['kind'], { look: BoardNode['look']; shape?: BoardNode['shape']; noun: string; part?: Part }> = {
  person: { look: 'filled', shape: 'hexagon', noun: 'you' },
  domain: { look: 'filled', shape: 'diamond', noun: 'personality domain', part: 'personality' },
  trait: { look: 'warm', noun: 'personality trait', part: 'personality' },
  area: { look: 'filled', shape: 'diamond', noun: 'area of abilities', part: 'abilities' },
  ability: { look: 'pale', noun: 'ability', part: 'abilities' },
  condition: { look: 'hollow', noun: 'condition', part: 'abilities' },
  impairment: { look: 'hollow', noun: 'impairment', part: 'abilities' },
  topic: { look: 'pale', shape: 'hexagon', noun: 'topic', part: 'topics' },
  skill: { look: 'warm', shape: 'hexagon', noun: 'skill', part: 'skills' },
  group: { look: 'filled', shape: 'diamond', noun: 'group' },
};

//a node's name as the rest of the site has it: domains and ability areas by their titles
function named(node: Shown) {
  if (node.kind === 'domain') return DOMAINS.find((d) => `domain:${d.key}` === node.id)?.title ?? node.label;
  if (node.kind === 'area') return CATEGORIES.find((c) => `area:${c.id}` === node.id)?.label ?? node.label;
  return node.label.charAt(0).toUpperCase() + node.label.slice(1);
}

//where they stand on a node, in a few words
function standing(node: Shown) {
  if (node.value !== null) return `${Math.round(node.value * 100)} out of 100`;
  if (node.rank !== null) return node.kind === 'topic' ? BLOOM_NAMES[node.rank - 1] : LEVEL_NAMES[node.rank - 1];
  return undefined;
}

const NO_ITEMS: never[] = [];

//the graph of everything they're linked to, with them in the middle. Picking a node names it and offers its tab
function MapOfThem({ profile, onOpen }: { profile: Profile; onOpen: (part: Part) => void }) {
  const [graph, setGraph] = useState<PersonGraph>();
  const [error, setError] = useState<string>();
  const [selected, setSelected] = useState<string>();
  const [layout] = useState(() => new BoardLayout());

  useEffect(() => {
    getGraph(profile.username).then(setGraph, (e: Error) => setError(e.message));
  }, [profile.username]);

  //the api's nodes and links, with what hangs straight off the person gathered under a hub for each kind
  const tree = useMemo(() => {
    if (!graph) return { shown: [] as Shown[], links: [] as GraphLink[] };
    const person = graph.nodes.find((n) => n.kind === 'person');
    const groupOf = (kind: Shown['kind']) => GROUPS.find((g) => g.of.includes(kind as GraphNode['kind']));
    const kindOf = new Map(graph.nodes.map((n) => [n.id, n.kind]));
    const used = GROUPS.filter((g) => graph.nodes.some((n) => g.of.includes(n.kind)));
    const shown: Shown[] = [
      ...graph.nodes,
      ...used.map((g) => ({ id: g.id, label: g.label, kind: 'group' as const, value: null, rank: null, part: g.part })),
    ];
    const links = graph.links.flatMap((l) => {
      const group = l.kind === 'has' && l.from === person?.id ? groupOf(kindOf.get(l.to)!) : undefined;
      return group ? [{ ...l, from: group.id }] : [l];
    });
    for (const g of used) links.unshift({ from: person!.id, to: g.id, kind: 'has', weight: null });
    return { shown, links };
  }, [graph]);
  const byId = useMemo(() => new Map(tree.shown.map((n) => [n.id, n])), [tree]);
  const person = tree.shown.find((n) => n.kind === 'person');
  //each node starts beside what it's under, a trait beside its domain and the domain beside them, so the board
  //settles into clusters
  const nodes = useMemo<BoardNode[]>(() => {
    const parent = new Map(tree.links.filter((l) => l.kind === 'has').map((l) => [l.to, l.from]));
    return tree.shown.map((n) => ({ id: n.id, label: named(n), look: LOOKS[n.kind].look, shape: LOOKS[n.kind].shape, from: parent.get(n.id) }));
  }, [tree]);
  //the tree, and what can affect an ability, are always drawn. What a skill takes is drawn only for the node picked,
  //since every skill's at once is a tangle
  const links = useMemo<BoardLink[]>(
    () =>
      tree.links
        .filter((l) => l.kind === 'has' || l.kind === 'affects' || l.from === selected || l.to === selected)
        .map((l) => ({
          from: l.from,
          to: l.to,
          kind: l.kind === 'has' ? (GROUP_BRANCH[l.to] ?? BRANCH[byId.get(l.to)?.kind ?? 'person']) : l.kind,
          weight: l.weight ?? undefined,
        })),
    [tree, selected, byId],
  );
  const crossLinks = tree.links.some((l) => l.kind.startsWith('takes_'));
  const focus = useMemo(() => (person ? { id: person.id } : undefined), [person]);

  const picked = selected ? byId.get(selected) : undefined;
  const look = picked && LOOKS[picked.kind];
  const part = picked?.part ?? look?.part;

  return (
    <div style={styles.map}>
      <h2 style={styles.heading}>Everything {profile.first_name} connects to</h2>
      {crossLinks && <p style={styles.hint}>Pick a skill to see what it takes, or a trait, ability or topic to see the skills that take it.</p>}
      {error ? (
        <AtlasError message={error} />
      ) : !graph ? (
        <Thinking label="Drawing the map" />
      ) : links.length === 0 ? (
        <p>Nothing on the map yet. It fills in as {profile.first_name} maps their personality, abilities, topics and skills.</p>
      ) : (
        <GraphBoard
          label={`Everything ${profile.first_name} connects to, and how those things link to each other`}
          noun="things"
          items={NO_ITEMS}
          visitors={nodes}
          links={links}
          kinds={KINDS}
          hierarchy="personality"
          layout={layout}
          selected={selected}
          focus={focus}
          height="min(640px, 75vh)"
          describe={(id) => {
            const n = byId.get(id);
            return n ? (n.kind === 'person' ? n.label : `${named(n)}, ${LOOKS[n.kind].noun}`) : id;
          }}
          onSelect={setSelected}
          title={
            picked &&
            look && (
              <div style={styles.picked}>
                <span style={styles.pickedName}>{picked.kind === 'person' ? picked.label : named(picked)}</span>
                <span style={styles.pickedKind}>
                  {picked.kind === 'person' ? `${profile.first_name}, in the middle of it all` : look.noun}
                  {standing(picked) && `, ${standing(picked)}`}
                </span>
                {part && (
                  <button className="comic-lift" style={styles.pickedGo} onClick={() => onOpen(part)}>
                    Open {PARTS.find((p) => p.id === part)!.label} ▶
                  </button>
                )}
              </div>
            )
          }
        />
      )}
    </div>
  );
}

const styles: Record<string, CSSProperties> = {
  section: {
    maxWidth: 1100,
    margin: '0 auto 32px',
    display: 'flex',
    flexDirection: 'column',
    gap: 24,
    fontSize: 19,
  },
  panel: {
    padding: '22px 28px 8px',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': 'var(--pale-blue)',
  } as CSSProperties,
  //wider than the profile's column, up to most of the screen, with a gutter on each side for the arrows
  stripWrap: {
    position: 'relative',
    width: 'min(1600px, calc(100vw - 48px))',
    marginLeft: 'calc(50% - min(800px, 50vw - 24px))',
    padding: '4px 56px 10px',
    boxSizing: 'border-box',
  },
  stripRow: {
    height: PHOTO_H + PHOTO_BORDER,
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    gap: PHOTO_GAP,
  },
  stripPhoto: {
    flex: 'none',
    padding: 0,
    background: ivory,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    overflow: 'hidden',
    cursor: 'pointer',
  },
  stripImg: {
    display: 'block',
  },
  stripArrow: {
    position: 'absolute',
    top: 'calc(50% - 22px)',
    width: 44,
    height: 44,
    background: ivory,
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '50%',
    boxShadow: `2px 3px 0 ${gunmetal}`,
    fontSize: 16,
    cursor: 'pointer',
  },
  addPhotos: {
    alignSelf: 'flex-start',
    padding: '6px 16px',
    background: ivory,
    color: brownRed,
    border: `2px dashed ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    fontFamily: comic,
    fontSize: 20,
    letterSpacing: 1,
    cursor: 'pointer',
  },
  cards: {
    display: 'grid',
    gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 230px), 1fr))',
    gap: 16,
  },
  card: {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'flex-start',
    gap: 6,
    padding: '14px 18px',
    textAlign: 'left',
    background: ivory,
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: 'inherit',
    fontSize: 17,
    lineHeight: 1.35,
    cursor: 'pointer',
  },
  cardTitle: {
    fontFamily: comic,
    fontSize: 28,
    letterSpacing: 1.5,
    lineHeight: 1,
    color: brownRed,
  },
  cardCount: {
    fontFamily: comic,
    fontSize: 18,
    letterSpacing: 0.5,
    color: blue,
  },
  cardGist: {
    flex: 1,
  },
  cardGo: {
    fontFamily: comic,
    fontSize: 18,
    letterSpacing: 1,
    color: brownRed,
  },
  map: {
    display: 'flex',
    flexDirection: 'column',
    gap: 12,
  },
  heading: {
    margin: 0,
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 30,
    letterSpacing: 1.5,
    color: brownRed,
  },
  hint: {
    margin: 0,
    fontSize: 17,
  },
  picked: {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'flex-end',
    gap: 4,
    textAlign: 'right',
  },
  pickedName: {
    fontFamily: comic,
    fontSize: 24,
    letterSpacing: 1,
    lineHeight: 1.1,
  },
  pickedKind: {
    fontSize: 15,
  },
  pickedGo: {
    padding: '2px 12px',
    background: brownRed,
    color: ivory,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: comic,
    fontSize: 18,
    letterSpacing: 1,
    cursor: 'pointer',
  },
};
