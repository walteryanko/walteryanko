import {useEffect, useId, useLayoutEffect, useRef, useState, type ButtonHTMLAttributes} from 'react';
import {createPortal} from 'react-dom';
import {autoUpdate, computePosition, flip, offset, shift} from '@floating-ui/dom';
import {Brush, CircleHelp, Drum, Eraser, Group, MousePointer2, Pencil, Play, RectangleHorizontal, Scissors, Search, VolumeX, type LucideIcon} from 'lucide-react';
import './studio-tools.css';

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {icon: LucideIcon; label: string; hint?: string};
export function ToolButton({icon: Icon, label, hint, className = '', ...props}: ButtonProps) {
  return <button type="button" {...props} className={`studio-tool ${className}`} aria-label={label} data-tip={hint || label}>
    <Icon size={17} aria-hidden="true" />
  </button>;
}

export function StudioHint({label, text}: {label: string; text: string}) {
  return <span tabIndex={0} role="img" aria-label={label} data-tip={text} className="studio-hint">
    <CircleHelp size={14} aria-hidden="true"/>
  </span>;
}

const toolIcons: Record<string, LucideIcon> = {
  select: MousePointer2, range: RectangleHorizontal, split: Scissors, glue: Group,
  erase: Eraser, zoom: Search, draw: Pencil, play: Play, drum: Drum, mute: VolumeX
};
export const editorIcon = (tool: string) => toolIcons[tool] || Brush;

// One tooltip for the desktop. Opening a dialog gives its controls a tooltip in the same top layer.
export function StudioTooltip() {
  const id = useId();
  const tip = useRef<HTMLDivElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  useEffect(() => {
    let hover: HTMLElement | null = null, focus: HTMLElement | null = null;
    let suppressed: HTMLElement | null = null;
    let timer = 0;
    const trigger = (target: EventTarget | null) => target instanceof Element ? target.closest<HTMLElement>('[data-tip]') : null;
    const inTip = (target: EventTarget | null) => target instanceof Node && tip.current?.contains(target);
    const update = (delay: number) => {
      window.clearTimeout(timer);
      const next = hover || focus;
      if (next !== suppressed) suppressed = null;
      if (!next || next === suppressed) { timer = window.setTimeout(() => setAnchor(null), delay); return; }
      timer = window.setTimeout(() => setAnchor(next.isConnected ? next : null), delay);
    };
    const over = (e: PointerEvent) => {
      if (e.pointerType === 'touch') return;
      if (inTip(e.target)) { window.clearTimeout(timer); return; }
      const next = trigger(e.target);
      if (next !== hover) { hover = next; update(240); }
    };
    const out = (e: PointerEvent) => {
      if (e.pointerType === 'touch' || inTip(e.relatedTarget)) return;
      if (inTip(e.target)) { hover = trigger(e.relatedTarget); update(100); return; }
      const next = trigger(e.relatedTarget);
      if (next !== hover) { hover = next; update(90); }
    };
    const enterFocus = (e: FocusEvent) => { focus = trigger(e.target); hover = null; update(0); };
    const leaveFocus = () => { focus = null; update(0); };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { window.clearTimeout(timer); suppressed = hover || focus; setAnchor(null); }
    };
    const reset = () => { window.clearTimeout(timer); hover = focus = null; setAnchor(null); };
    document.addEventListener('pointerover', over);
    document.addEventListener('pointerout', out);
    document.addEventListener('focusin', enterFocus);
    document.addEventListener('focusout', leaveFocus);
    document.addEventListener('keydown', key);
    window.addEventListener('blur', reset);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('pointerover', over);
      document.removeEventListener('pointerout', out);
      document.removeEventListener('focusin', enterFocus);
      document.removeEventListener('focusout', leaveFocus);
      document.removeEventListener('keydown', key);
      window.removeEventListener('blur', reset);
    };
  }, []);
  useLayoutEffect(() => {
    const element = tip.current;
    if (!anchor || !element) return;
    let active = true;
    const ids = (anchor.getAttribute('aria-describedby') || '').split(/\s+/).filter(Boolean);
    anchor.setAttribute('aria-describedby', [...ids, id].join(' '));
    const stop = autoUpdate(anchor, element, async () => {
      if (!anchor.isConnected || !anchor.getClientRects().length) { setAnchor(null); return; }
      const pos = await computePosition(anchor, element, {strategy:'fixed', placement:'bottom', middleware:[offset(5), flip({padding:6}), shift({padding:6})]});
      if (active) Object.assign(element.style, {left:pos.x+'px', top:pos.y+'px', visibility:'visible'});
    });
    return () => {
      active = false; stop();
      const remaining = (anchor.getAttribute('aria-describedby') || '').split(/\s+/).filter(item => item && item !== id);
      if (remaining.length) anchor.setAttribute('aria-describedby', remaining.join(' ')); else anchor.removeAttribute('aria-describedby');
    };
  }, [anchor, id]);
  return anchor && createPortal(<div key={id} ref={tip} id={id} role="tooltip" className="studio-tooltip">{anchor.dataset.tip}</div>, anchor.closest('dialog[open]') || document.body);
}
