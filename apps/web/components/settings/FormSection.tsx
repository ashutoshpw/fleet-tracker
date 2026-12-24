// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from '@/components/ui/accordion';

interface Props {
  title: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}

/** A part of a form that can be folded away. Fields inside are stacked. */
export function FormSection({ title, defaultOpen = false, children }: Props) {
  return (
    <Accordion
      type="single"
      collapsible
      defaultValue={defaultOpen ? 'section' : undefined}
      className="rounded-md border bg-card px-4"
    >
      <AccordionItem value="section">
        <AccordionTrigger>{title}</AccordionTrigger>
        {/* Focus rings are wider than the fields, so they need room inside the clipped area. */}
        <AccordionContent className="-mx-1 flex flex-col gap-4 px-1">{children}</AccordionContent>
      </AccordionItem>
    </Accordion>
  );
}
