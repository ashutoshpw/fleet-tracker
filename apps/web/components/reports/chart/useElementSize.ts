import { useLayoutEffect, useState } from 'react';

interface Size {
  width: number;
  height: number;
}

/** Follows the size of an element. Returns a ref for the element and its size, null at first. */
export const useElementSize = (): [(element: HTMLElement | null) => void, Size | null] => {
  const [element, setElement] = useState<HTMLElement | null>(null);
  const [size, setSize] = useState<Size | null>(null);

  useLayoutEffect(() => {
    if (!element) {
      return undefined;
    }
    const measure = () =>
      setSize((previous) => {
        const width = element.clientWidth;
        const height = element.clientHeight;
        return previous?.width === width && previous.height === height
          ? previous
          : { width, height };
      });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  return [setElement, size];
};
