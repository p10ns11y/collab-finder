import { useEffect, useState } from 'react';

const hasMM = () => typeof window.matchMedia === 'function';
const match = (q: string) => hasMM() && window.matchMedia(q).matches;

export function useMedia(query: string): boolean {
  const [on, setOn] = useState(() => match(query));
  useEffect(() => {
    if (!hasMM()) return undefined;
    const list = window.matchMedia(query);
    const update = () => setOn(list.matches);
    update();
    list.addEventListener('change', update);
    return () => list.removeEventListener('change', update);
  }, [query]);
  return on;
}

export const useNarrow = () => useMedia('(max-width: 767px)');
