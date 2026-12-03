import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type SimulationLinkDatum, type SimulationNodeDatum } from 'd3-force';
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { comic, gunmetal } from '../shared_components/palette';
import { KINDS, type LinkKind, type Network } from './api';

// Your people as one picture: you in the middle, the people you've drawn links to around you, and the links between
// them, colored by how they know each other. People you haven't sorted yet hang off you in grey, and where people work
// can be shown as squares they link to. It's one canvas, so thousands of people stay smooth: drag to move, scroll or
// pinch to zoom, and click someone to pick them.

//the canvas can't read css variables, so these are App.css's
const COLOR: Record<LinkKind | 'job' | 'unsorted', string> = {
  partner: '#ad2831', family: '#d0782a', friend: '#2f9a5a', acquaintance: '#93c5a0', colleague: '#6a8eae', job: '#393d3f', unsorted: '#b9b9b9',
};
const INK = '#393d3f';
const BROWN_RED = '#ad2831';
const IVORY = '#fffce8';
const CINNAMON = '#a77464';
const PALE_BLUE = '#cfdeec';

type Kind = LinkKind | 'job' | 'unsorted';

interface Node extends SimulationNodeDatum {
  id: string;
  name: string;
  shape: 'me' | 'person' | 'organization';
}

interface Edge extends SimulationLinkDatum<Node> {
  kind: Kind;
  width: number;
}

interface NetworkGraphProps {
  network: Network;
  selected?: string;
  onSelect: (id: string | undefined) => void;
}

//where each node was, kept across changes so the picture doesn't jump when a link is added
const placed = new Map<string, { x: number; y: number }>();

export function NetworkGraph({ network, selected, onSelect }: NetworkGraphProps) {
  const [shown, setShown] = useState<Record<Kind, boolean>>(() => ({
    partner: true, family: true, friend: true, acquaintance: true, colleague: true, job: false, unsorted: network.people.length <= 400,
  }));
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef({ x: 0, y: 0, k: 1 }); //the canvas's center in graph space, and the zoom
  const graph = useRef<{ nodes: Node[]; edges: Edge[] }>({ nodes: [], edges: [] });
  const hover = useRef<Node>(undefined);
  const draw = useRef(() => {});
  const onSelectRef = useRef(onSelect);
  useEffect(() => {
    onSelectRef.current = onSelect;
  }, [onSelect]);

  //the nodes and edges the shown kinds bring on
  const { nodes, edges } = useMemo(() => {
    const linked = new Set<string>([network.me]);
    const edges: Edge[] = [];
    for (const r of network.relationships) {
      if (!shown[r.kind]) continue;
      edges.push({ source: r.from, target: r.to, kind: r.kind, width: 1.5 + (r.closeness ?? 2) * 0.7 });
      linked.add(r.from).add(r.to);
    }
    const organizations = new Map<string, string>();
    if (shown.job) {
      for (const j of network.jobs) {
        const id = `org:${j.organization.toLowerCase()}`;
        organizations.set(id, j.organization);
        edges.push({ source: j.person, target: id, kind: 'job', width: 1.2 });
        linked.add(j.person);
      }
    }
    if (shown.unsorted) {
      const drawn = new Set(network.relationships.flatMap((r) => [r.from, r.to]));
      for (const p of network.people) {
        if (drawn.has(p.id)) continue;
        edges.push({ source: network.me, target: p.id, kind: 'unsorted', width: 1 });
        linked.add(p.id);
      }
    }
    const people = network.people.filter((p) => linked.has(p.id));
    const nodes: Node[] = [
      { id: network.me, name: network.name || 'You', shape: 'me', fx: 0, fy: 0 },
      ...people.map((p): Node => ({ id: p.id, name: p.name, shape: 'person' })),
      ...[...organizations].map(([id, name]): Node => ({ id, name, shape: 'organization' })),
    ];
    for (const n of nodes) Object.assign(n, n.shape === 'me' ? {} : placed.get(n.id));
    const ids = new Set(nodes.map((n) => n.id));
    return { nodes, edges: edges.filter((e) => ids.has(e.source as string) && ids.has(e.target as string)) };
  }, [network, shown]);

  //lays it out, drawing as it settles
  useEffect(() => {
    graph.current = { nodes, edges };
    const simulation = forceSimulation(nodes)
      .force('link', forceLink<Node, Edge>(edges).id((n) => n.id).distance((e) => (e.kind === 'unsorted' ? 260 : e.kind === 'job' ? 70 : 90)).strength((e) => (e.kind === 'unsorted' ? 0.05 : 0.4)))
      .force('charge', forceManyBody().strength(nodes.length > 1500 ? -20 : -120).distanceMax(600))
      .force('collide', forceCollide<Node>((n) => radius(n) + 3))
      .force('x', forceX(0).strength(0.02))
      .force('y', forceY(0).strength(0.02))
      .alpha(nodes.every((n) => n.shape === 'me' || placed.has(n.id)) ? 0.15 : 1)
      .on('tick', () => {
        for (const n of nodes) placed.set(n.id, { x: n.x ?? 0, y: n.y ?? 0 });
        draw.current();
      });
    return () => {
      simulation.stop();
    };
  }, [nodes, edges]);

  //the drawing, in graph space through the view, redrawn whenever this renders
  useLayoutEffect(() => {
    draw.current = () => {
      const c = canvas.current;
      const ctx = c?.getContext('2d');
      if (!c || !ctx) return;
      const { x, y, k } = view.current;
      const dpr = window.devicePixelRatio || 1;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, c.clientWidth, c.clientHeight);
      ctx.translate(c.clientWidth / 2, c.clientHeight / 2);
      ctx.scale(k, k);
      ctx.translate(-x, -y);

      const near = new Set<string>();
      for (const e of graph.current.edges) {
        const [s, t] = [e.source as Node, e.target as Node];
        if (s.id === selected) near.add(t.id);
        if (t.id === selected) near.add(s.id);
      }
      for (const e of graph.current.edges) {
        const [s, t] = [e.source as Node, e.target as Node];
        const lit = !selected || s.id === selected || t.id === selected;
        ctx.globalAlpha = lit ? (e.kind === 'unsorted' ? 0.5 : 0.85) : 0.12;
        ctx.strokeStyle = COLOR[e.kind];
        ctx.lineWidth = e.width / Math.sqrt(k);
        ctx.setLineDash(e.kind === 'job' ? [4, 4] : []);
        ctx.beginPath();
        ctx.moveTo(s.x ?? 0, s.y ?? 0);
        ctx.lineTo(t.x ?? 0, t.y ?? 0);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      const labelled = k > 1.1 || graph.current.nodes.length < 60;
      for (const n of graph.current.nodes) {
        const r = radius(n);
        const lit = !selected || n.id === selected || near.has(n.id);
        ctx.globalAlpha = lit ? 1 : 0.25;
        ctx.fillStyle = n.shape === 'me' ? CINNAMON : n.shape === 'organization' ? PALE_BLUE : IVORY;
        ctx.strokeStyle = n.id === selected ? BROWN_RED : INK;
        ctx.lineWidth = (n.id === selected ? 4 : 2.5) / Math.sqrt(k);
        ctx.beginPath();
        if (n.shape === 'organization') ctx.rect((n.x ?? 0) - r, (n.y ?? 0) - r, r * 2, r * 2);
        else ctx.arc(n.x ?? 0, n.y ?? 0, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        if (labelled || n.shape === 'me' || n.id === selected || near.has(n.id) || n === hover.current) {
          ctx.font = `${(n.shape === 'me' ? 18 : 14) / Math.sqrt(k)}px 'Patrick Hand', 'Comic Sans MS', cursive`;
          ctx.textAlign = 'center';
          ctx.lineWidth = 4 / Math.sqrt(k);
          ctx.strokeStyle = 'white';
          ctx.fillStyle = INK;
          const ty = (n.y ?? 0) + r + 15 / Math.sqrt(k);
          ctx.strokeText(n.name, n.x ?? 0, ty);
          ctx.fillText(n.name, n.x ?? 0, ty);
        }
      }
      ctx.globalAlpha = 1;
    };
    draw.current();
  });

  //keeps the canvas the size of its box, at the screen's resolution
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const fit = () => {
      const dpr = window.devicePixelRatio || 1;
      c.width = c.clientWidth * dpr;
      c.height = c.clientHeight * dpr;
      draw.current();
    };
    const observer = new ResizeObserver(fit);
    observer.observe(c);
    return () => observer.disconnect();
  }, []);

  //dragging pans, the wheel and a pinch zoom about the pointer, and a click picks whoever's under it
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const pointers = new Map<number, { x: number; y: number }>();
    let moved = 0;
    const toGraph = (px: number, py: number) => {
      const rect = c.getBoundingClientRect();
      const { x, y, k } = view.current;
      return { x: x + (px - rect.left - rect.width / 2) / k, y: y + (py - rect.top - rect.height / 2) / k };
    };
    const under = (px: number, py: number) => {
      const p = toGraph(px, py);
      let best: Node | undefined;
      let bestD = Infinity;
      for (const n of graph.current.nodes) {
        const d = Math.hypot((n.x ?? 0) - p.x, (n.y ?? 0) - p.y);
        if (d < radius(n) + 6 / view.current.k && d < bestD) [best, bestD] = [n, d];
      }
      return best;
    };
    const zoom = (factor: number, px: number, py: number) => {
      const before = toGraph(px, py);
      view.current.k = Math.min(8, Math.max(0.05, view.current.k * factor));
      const after = toGraph(px, py);
      view.current.x += before.x - after.x;
      view.current.y += before.y - after.y;
      draw.current();
    };
    const down = (e: PointerEvent) => {
      c.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      moved = 0;
    };
    const move = (e: PointerEvent) => {
      const last = pointers.get(e.pointerId);
      if (!last) {
        const n = under(e.clientX, e.clientY);
        if (n !== hover.current) {
          hover.current = n;
          c.style.cursor = n ? 'pointer' : 'grab';
          draw.current();
        }
        return;
      }
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()];
        const other = [...pointers.entries()].find(([id]) => id !== e.pointerId)![1];
        const was = Math.hypot(a.x - b.x, a.y - b.y);
        pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
        const now = Math.hypot(e.clientX - other.x, e.clientY - other.y);
        if (was > 0) zoom(now / was, (e.clientX + other.x) / 2, (e.clientY + other.y) / 2);
        moved += 10;
        return;
      }
      moved += Math.abs(e.clientX - last.x) + Math.abs(e.clientY - last.y);
      view.current.x -= (e.clientX - last.x) / view.current.k;
      view.current.y -= (e.clientY - last.y) / view.current.k;
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      draw.current();
    };
    const up = (e: PointerEvent) => {
      pointers.delete(e.pointerId);
      if (moved < 6 && pointers.size === 0) onSelectRef.current(under(e.clientX, e.clientY)?.id);
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      zoom(Math.exp(-e.deltaY * 0.0015), e.clientX, e.clientY);
    };
    c.addEventListener('pointerdown', down);
    c.addEventListener('pointermove', move);
    c.addEventListener('pointerup', up);
    c.addEventListener('pointercancel', up);
    c.addEventListener('wheel', wheel, { passive: false });
    return () => {
      c.removeEventListener('pointerdown', down);
      c.removeEventListener('pointermove', move);
      c.removeEventListener('pointerup', up);
      c.removeEventListener('pointercancel', up);
      c.removeEventListener('wheel', wheel);
    };
  }, []);

  const counts = {
    ...Object.fromEntries(KINDS.map(({ kind }) => [kind, network.relationships.filter((r) => r.kind === kind).length])),
    job: network.jobs.length,
    unsorted: network.people.length - new Set(network.relationships.flatMap((r) => [r.from, r.to]).filter((id) => id !== network.me)).size,
  } as Record<Kind, number>;
  const legend: [Kind, string][] = [
    ...KINDS.map(({ kind, plural }): [Kind, string] => [kind, plural[0].toUpperCase() + plural.slice(1)]),
    ['job', 'Where they work'],
    ['unsorted', 'Not sorted yet'],
  ];

  return (
    <div style={styles.wrap}>
      <canvas ref={canvas} style={styles.canvas} role="img" aria-label={`Your people: ${nodes.length - 1} people and ${edges.length} links`} />
      <div style={styles.legend}>
        {legend.map(([kind, label]) => (
          <button key={kind} className="comic-lift" style={{ ...styles.toggle, ...(shown[kind] ? {} : styles.off) }} aria-pressed={shown[kind]}
            onClick={() => setShown((s) => ({ ...s, [kind]: !s[kind] }))}>
            <svg width={28} height={10} aria-hidden>
              <path d="M 2 5 H 26" stroke={COLOR[kind]} strokeWidth={4} strokeDasharray={kind === 'job' ? '4 4' : undefined} strokeLinecap="round" />
            </svg>
            {label} <span style={styles.count}>{counts[kind]}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

const radius = (n: Node) => (n.shape === 'me' ? 26 : n.shape === 'organization' ? 9 : 10);

const styles: Record<string, CSSProperties> = {
  wrap: {
    position: 'relative',
    display: 'flex',
    flexDirection: 'column',
    gap: 10,
    height: '100%',
  },
  canvas: {
    flex: 1,
    minHeight: 0,
    width: '100%',
    touchAction: 'none',
    cursor: 'grab',
    background: '#fff',
    border: `4px solid ${gunmetal}`,
    borderRadius: 'var(--wobbly)',
  },
  legend: {
    display: 'flex',
    flexWrap: 'wrap',
    gap: 8,
  },
  toggle: {
    display: 'flex',
    alignItems: 'center',
    gap: 6,
    padding: '3px 12px',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    fontFamily: comic,
    fontSize: 17,
    letterSpacing: 1,
    cursor: 'pointer',
  },
  off: {
    opacity: 0.45,
  },
  count: {
    fontFamily: 'var(--font-hand)',
    fontSize: 15,
    opacity: 0.8,
  },
};
