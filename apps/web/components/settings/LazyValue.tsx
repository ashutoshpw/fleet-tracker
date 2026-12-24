// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';

/** A link that loads a value when it is pressed, for things that cost a request per row. */
export function LazyValue({ load }: { load: () => Promise<string> }) {
  const t = useTranslation();
  const [value, setValue] = useState<string>();
  const handleLoad = useCatch(async () => setValue(await load()));

  if (value !== undefined) {
    return value;
  }
  return (
    <Button variant="link" className="h-auto p-0 font-normal" onClick={handleLoad}>
      {t('reportShow')}
    </Button>
  );
}
