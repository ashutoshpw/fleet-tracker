// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState, type ReactNode } from 'react';
import { SearchIcon } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/lib/i18n/provider';

const typingPause = 500;

interface Props {
  keyword: string;
  /** Called when typing pauses. */
  setKeyword: (keyword: string) => void;
  /** Switches and buttons next to the search field. */
  children?: ReactNode;
}

export function SearchHeader({ keyword, setKeyword, children }: Props) {
  const t = useTranslation();
  const [input, setInput] = useState(keyword);
  const apply = useEffectEvent(() => {
    if (input !== keyword) {
      setKeyword(input);
    }
  });

  useEffect(() => {
    const timer = setTimeout(() => apply(), typingPause);
    return () => clearTimeout(timer);
  }, [input]);

  return (
    <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2 p-3 md:px-4 print:hidden">
      <div className="relative min-w-40 flex-1 md:max-w-sm">
        <SearchIcon className="pointer-events-none absolute inset-y-0 start-3 my-auto size-4 text-muted-foreground" />
        <Input
          type="search"
          aria-label={t('sharedSearch')}
          placeholder={t('sharedSearch')}
          className="ps-9"
          value={input}
          onChange={(event) => setInput(event.target.value)}
        />
      </div>
      {children}
    </div>
  );
}
