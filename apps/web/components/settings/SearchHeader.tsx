// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState } from 'react';
import { SearchIcon } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/lib/i18n/provider';

const typingPause = 500;

interface Props {
  keyword: string;
  /** Called when typing pauses. */
  setKeyword: (keyword: string) => void;
}

export function SearchHeader({ keyword, setKeyword }: Props) {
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
    <div className="relative shrink-0 p-3 md:px-4 print:hidden">
      <SearchIcon className="pointer-events-none absolute inset-y-0 start-6 my-auto size-4 text-muted-foreground md:start-7" />
      <Input
        type="search"
        aria-label={t('sharedSearch')}
        placeholder={t('sharedSearch')}
        className="ps-9 md:max-w-sm"
        value={input}
        onChange={(event) => setInput(event.target.value)}
      />
    </div>
  );
}
