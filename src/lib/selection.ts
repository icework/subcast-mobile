export const EDITABLE_SELECTOR = 'input, textarea, select, [contenteditable=""], [contenteditable="true"]';
export const CLEAR_SELECTION_EVENT = "subcast-clear-selection";

function selectionHost(range: Range): HTMLElement | null {
  const node = range.commonAncestorContainer;
  return (node.nodeType === 1 ? node : node.parentElement) as HTMLElement | null;
}

export function hasActiveSelection(): boolean {
  const s = window.getSelection();
  if (!s || s.isCollapsed || !s.rangeCount) return false;
  const host = selectionHost(s.getRangeAt(0));
  if (!host || !host.isConnected || host.closest("[hidden], .tab-pane.off")) return false;
  return true;
}

export function isHorizontallyScrollable(target: EventTarget | null, boundary: HTMLElement | null): boolean {
  let el: HTMLElement | null =
    target instanceof Element ? (target as HTMLElement) : target instanceof Node ? target.parentElement : null;
  while (el && el !== boundary) {
    if (el.scrollWidth > el.clientWidth + 1) {
      const overflowX = getComputedStyle(el).overflowX;
      if (overflowX === "auto" || overflowX === "scroll") return true;
    }
    el = el.parentElement;
  }
  return false;
}

export function clearReadingSelection(): void {
  const s = window.getSelection();
  if (s && !s.isCollapsed && s.rangeCount) {
    const host = selectionHost(s.getRangeAt(0));
    if (!host?.closest(EDITABLE_SELECTOR)) {
      s.removeAllRanges();
    }
  }
  window.dispatchEvent(new CustomEvent(CLEAR_SELECTION_EVENT));
}
