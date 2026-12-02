import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';

export interface SelectOption<T extends string> {
  value: T;
  label: string;
}

//options under a heading, such as Friends or Family
export interface SelectGroup<T extends string> {
  label: string;
  options: SelectOption<T>[];
}

interface SelectProps<T extends string> {
  value: T;
  options: (SelectOption<T> | SelectGroup<T>)[];
  onChange: (value: T) => void;
  label: string; //what it picks, for screen readers
  disabled?: boolean;
  style?: CSSProperties; //on the button, such as a width
}

const isGroup = <T extends string>(o: SelectOption<T> | SelectGroup<T>): o is SelectGroup<T> => 'options' in o;

//how far the list reaches before it scrolls, and how close to the window's edges it goes
const MAX_HEIGHT = 320;
const MARGIN = 8;

//a hand-drawn dropdown: an inked button that pops open a list of options, grouped under headings, with a scribbled tick
//by the one picked. The list opens over the page, so a panel around the button can't clip or cover it
export function Select<T extends string>({ value, options, onChange, label, disabled, style }: SelectProps<T>) {
  const flat = options.flatMap((o) => (isGroup(o) ? o.options : [o]));
  const current = flat.find((o) => o.value === value);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0); //index into flat of the highlighted option
  const [place, setPlace] = useState<CSSProperties>();
  const shown = open && !!place; //drawn, which is once it's placed
  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const typed = useRef({ text: '', at: 0 });
  const id = useId();
  const optionId = (i: number) => `${id}-option-${i}`;

  const show = () => {
    setActive(Math.max(0, flat.findIndex((o) => o.value === value)));
    setOpen(true);
  };
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) triggerRef.current?.focus();
  };
  const choose = (i: number) => {
    const option = flat[i];
    if (!option) return;
    close(true);
    if (option.value !== value) onChange(option.value);
  };

  //below the button, or above it when there's more room there, and inside the window. Followed while the page scrolls,
  //but not while the list itself does
  useLayoutEffect(() => {
    if (!open) return;
    const follow = (e?: Event) => {
      if (e?.target instanceof Node && listRef.current?.contains(e.target)) return;
      const box = triggerRef.current?.getBoundingClientRect();
      if (!box) return;
      const width = Math.min(Math.max(box.width, 220), window.innerWidth - MARGIN * 2);
      const left = Math.min(Math.max(box.left, MARGIN), window.innerWidth - width - MARGIN);
      const below = window.innerHeight - box.bottom - MARGIN * 2;
      const above = box.top - MARGIN * 2;
      setPlace(below >= Math.min(MAX_HEIGHT, above) || below >= MAX_HEIGHT
        ? { top: box.bottom + 6, left, width, maxHeight: Math.min(MAX_HEIGHT, below) }
        : { bottom: window.innerHeight - box.top + 6, left, width, maxHeight: Math.min(MAX_HEIGHT, above) });
    };
    follow();
    window.addEventListener('scroll', follow, true);
    window.addEventListener('resize', follow);
    return () => {
      window.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', follow);
    };
  }, [open]);

  //focus moves into the list once it's drawn, and a press anywhere else closes it
  useEffect(() => {
    if (!shown) return;
    listRef.current?.focus({ preventScroll: true });
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (!listRef.current?.contains(target) && !triggerRef.current?.contains(target)) setOpen(false);
    };
    document.addEventListener('pointerdown', onPointerDown);
    return () => document.removeEventListener('pointerdown', onPointerDown);
  }, [shown]);

  //keep the highlighted option in view as it moves, and only then, so scrolling the list isn't pulled back to it
  useEffect(() => {
    if (shown) document.getElementById(`${id}-option-${active}`)?.scrollIntoView({ block: 'nearest' });
  }, [shown, active, id]);

  const onTriggerKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    if (['ArrowDown', 'ArrowUp'].includes(e.key)) {
      e.preventDefault();
      show();
    }
  };

  const onListKeyDown = (e: KeyboardEvent<HTMLUListElement>) => {
    const last = flat.length - 1;
    const keys: Record<string, () => void> = {
      ArrowDown: () => setActive((i) => Math.min(last, i + 1)),
      ArrowUp: () => setActive((i) => Math.max(0, i - 1)),
      PageDown: () => setActive((i) => Math.min(last, i + 8)),
      PageUp: () => setActive((i) => Math.max(0, i - 8)),
      Home: () => setActive(0),
      End: () => setActive(last),
      Enter: () => choose(active),
      ' ': () => choose(active),
      Escape: () => close(true),
    };
    if (e.key === 'Tab') return close(false);
    if (keys[e.key] && !(e.key === ' ' && typed.current.text)) {
      e.preventDefault();
      e.stopPropagation(); //an Escape here shouldn't also close anything around it
      return keys[e.key]();
    }
    //typing jumps to the first option that starts with what's been typed in the last moment
    if (e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const now = Date.now();
      typed.current = { text: (now - typed.current.at < 700 ? typed.current.text : '') + e.key.toLowerCase(), at: now };
      const found = flat.findIndex((o) => o.label.toLowerCase().startsWith(typed.current.text));
      if (found >= 0) setActive(found);
    }
  };

  let index = 0;
  const item = (o: SelectOption<T>) => {
    const i = index++;
    const picked = o.value === value;
    return (
      <li
        key={o.value}
        id={optionId(i)}
        role="option"
        aria-selected={picked}
        style={{ ...styles.option, ...(i === active ? styles.active : undefined) }}
        onPointerMove={() => i !== active && setActive(i)}
        onClick={() => choose(i)}
      >
        <svg viewBox="0 0 24 24" style={{ ...styles.tick, ...(picked ? undefined : { visibility: 'hidden' }) }} aria-hidden>
          <path d="M4 13 C6 15 8 17 10 20 C13 13 17 7 21 3" fill="none" stroke="var(--brown-red)" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        {o.label}
      </li>
    );
  };

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className="comic-lift"
        style={{ ...styles.trigger, ...(disabled ? styles.disabled : undefined), ...style }}
        disabled={disabled}
        aria-label={`${label}: ${current?.label ?? 'none'}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => (open ? close(false) : show())}
        onKeyDown={onTriggerKeyDown}
      >
        <span style={styles.value}>{current?.label ?? ''}</span>
        <svg viewBox="0 0 16 12" style={{ ...styles.caret, ...(open ? styles.caretOpen : undefined) }} aria-hidden>
          <path d="M2 3 C5 6 6 8 8 10 C10 7 12 5 14 2" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      {open && place && createPortal(
        <ul
          ref={listRef}
          role="listbox"
          tabIndex={-1}
          aria-label={label}
          aria-activedescendant={optionId(active)}
          className="comic-pop"
          style={{ ...styles.list, ...place }}
          onKeyDown={onListKeyDown}
        >
          {options.map((o) => isGroup(o) ? (
            <li key={`group-${o.label}`} role="presentation">
              <div style={styles.heading} aria-hidden>{o.label}</div>
              <ul role="group" aria-label={o.label} style={styles.group}>{o.options.map(item)}</ul>
            </li>
          ) : item(o))}
        </ul>,
        document.body,
      )}
    </>
  );
}

const gunmetal = 'var(--gunmetal-black)';
const rounded = '14px 8px 16px 10px / 8px 16px 10px 14px';

const styles: Record<string, CSSProperties> = {
  trigger: {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: 10,
    minWidth: 180,
    padding: '6px 12px',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: rounded,
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: 'var(--font-hand)',
    fontSize: 19,
    textAlign: 'left',
  },
  disabled: {
    opacity: 0.55,
  },
  value: {
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  },
  caret: {
    width: 16,
    height: 12,
    flex: 'none',
    transition: 'rotate 220ms var(--bounce)',
  },
  caretOpen: {
    rotate: '180deg',
  },
  //tilted a touch, like it was pasted onto the page
  list: {
    '--tilt': '-0.5deg',
    position: 'fixed',
    zIndex: 1000,
    boxSizing: 'border-box',
    margin: 0,
    padding: 8,
    listStyle: 'none',
    overflowY: 'auto',
    overscrollBehavior: 'contain',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: rounded,
    boxShadow: `5px 6px 0 ${gunmetal}`,
    fontFamily: 'var(--font-hand)',
    outline: 'none',
  } as CSSProperties,
  heading: {
    margin: '8px 8px 2px',
    fontFamily: 'var(--font-comic)',
    fontSize: 16,
    letterSpacing: 1.5,
    color: 'var(--brown-red)',
    borderBottom: '2px dashed var(--pale-red)',
  },
  group: {
    listStyle: 'none',
    margin: 0,
    padding: 0,
  },
  option: {
    display: 'flex',
    alignItems: 'center',
    gap: 6,
    padding: '4px 8px',
    borderRadius: rounded,
    fontSize: 19,
    cursor: 'pointer',
  },
  active: {
    background: 'var(--pale-blue)',
  },
  tick: {
    width: 18,
    height: 18,
    flex: 'none',
  },
};
