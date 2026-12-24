import AxeBuilder from '@axe-core/playwright';
import { expect, type Page, type TestInfo } from '@playwright/test';

/** Finds text and controls that nobody can read or press: outside the window, cut off, or under one another. */
const findLayoutFaults = () => {
  const name = (element: Element) => {
    const text = element.getAttribute('aria-label') ?? element.textContent ?? '';
    return `${element.tagName.toLowerCase()} "${text.trim().replaceAll(/\s+/g, ' ').slice(0, 40)}"`;
  };
  const scrolls = (element: Element, axis: 'x' | 'y') => {
    for (let at: Element | null = element; at; at = at.parentElement) {
      const overflow = getComputedStyle(at)[axis === 'x' ? 'overflowX' : 'overflowY'];
      if (overflow === 'auto' || overflow === 'scroll') {
        return true;
      }
    }
    return false;
  };
  const isShown = (element: Element) =>
    element.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
    !element.closest('.maplibregl-map, .sr-only, [aria-hidden=true], [inert]');
  const faults = new Set<string>();

  const controls = [...document.querySelectorAll('button, a[href], input, [role=combobox]')]
    .filter(isShown)
    .map((element) => ({ element, box: element.getBoundingClientRect() }))
    .filter(({ box }) => box.width > 1 && box.height > 1);
  for (const { element, box } of controls) {
    if ((box.right > innerWidth + 1 || box.left < -1) && !scrolls(element, 'x')) {
      faults.add(`${name(element)} is outside the window`);
    }
    for (const other of controls) {
      const width = Math.min(box.right, other.box.right) - Math.max(box.left, other.box.left);
      const height = Math.min(box.bottom, other.box.bottom) - Math.max(box.top, other.box.top);
      const isSibling = element.parentElement === other.element.parentElement;
      if (element !== other.element && isSibling && width > 2 && height > 2) {
        faults.add(`${name(element)} and ${name(other.element)} overlap`);
      }
    }
  }
  for (const element of document.querySelectorAll('body *')) {
    const hasText = [...element.childNodes].some(
      (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
    );
    const style = getComputedStyle(element);
    // Text for screen readers only has a box of one pixel.
    if (!hasText || !isShown(element) || style.display === 'inline' || element.clientWidth <= 1) {
      continue;
    }
    // Long names may end in an ellipsis. Anything else has to fit.
    if (
      style.overflowX !== 'auto' &&
      style.textOverflow !== 'ellipsis' &&
      element.scrollWidth > element.clientWidth + 2 &&
      element.clientWidth > 0
    ) {
      faults.add(`${name(element)} is wider than its box`);
    }
  }
  return [...faults];
};

/** Takes a picture and checks what a picture would show: contrast, names for screen readers and the layout. */
export const look = async (page: Page, testInfo: TestInfo, name: string) => {
  await page.screenshot({ path: testInfo.outputPath(`${name}.png`) });
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .exclude('.maplibregl-canvas-container')
    .exclude('.maplibregl-ctrl-attrib')
    // What lies behind an open dialog. The dialog keeps the focus inside.
    .exclude('[data-aria-hidden=true]')
    .analyze();
  const faults = violations.flatMap(({ id, nodes }) =>
    nodes.slice(0, 5).map(({ target, any, html }) => {
      const reason = any[0]?.message ?? '';
      return `${id}: ${target.join(' ')} ${reason} ${html.slice(0, 160)}`;
    }),
  );
  faults.push(...(await page.evaluate(findLayoutFaults)));
  expect.soft(faults, name).toEqual([]);
};
