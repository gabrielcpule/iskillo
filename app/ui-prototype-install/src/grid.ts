// PROTOTYPE: roving tabindex for a 2-D grid of buttons marked data-r / data-c.
import { useState, type KeyboardEvent } from 'react';

export function useRovingGrid(rows: number, cols: number) {
  const [pos, setPos] = useState({ r: 0, c: 0 });
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const t = e.target as HTMLElement;
    if (t.dataset.r === undefined) return;
    let { r, c } = { r: Number(t.dataset.r), c: Number(t.dataset.c) };
    if (e.key === 'ArrowRight') c = Math.min(cols - 1, c + 1);
    else if (e.key === 'ArrowLeft') c = Math.max(0, c - 1);
    else if (e.key === 'ArrowDown') r = Math.min(rows - 1, r + 1);
    else if (e.key === 'ArrowUp') r = Math.max(0, r - 1);
    else if (e.key === 'Home') c = 0;
    else if (e.key === 'End') c = cols - 1;
    else return;
    e.preventDefault();
    e.stopPropagation();
    setPos({ r, c });
    const next = e.currentTarget.querySelector<HTMLElement>(`[data-r="${r}"][data-c="${c}"]`);
    next?.focus();
  };
  const cellProps = (r: number, c: number) => ({
    'data-r': r,
    'data-c': c,
    tabIndex: pos.r === r && pos.c === c ? 0 : -1,
    onFocus: () => setPos({ r, c }),
  });
  return { onKeyDown, cellProps };
}
