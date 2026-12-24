'use client';

import { useState, type ReactNode } from 'react';
import { CheckIcon, ChevronDownIcon, PlusIcon, XIcon } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';

export interface ComboboxOption {
  key: string;
  title: string;
  group?: string;
  /** A short remark at the end of the row. */
  hint?: string;
}

interface Props {
  id?: string;
  options: readonly ComboboxOption[];
  selected: readonly string[];
  /** Called with the key that was pressed. The caller decides what it changes. */
  onToggle: (key: string) => void;
  onClear?: () => void;
  /** Lets the user enter a key that is not in the list. */
  onCreate?: (key: string) => void;
  onOpenChange?: (open: boolean) => void;
  multiple?: boolean;
  /** Keeps a multiple selection on one line: the first item and a count of the others. */
  singleLine?: boolean;
  placeholder?: ReactNode;
  loading?: boolean;
  disabled?: boolean;
  className?: string;
}

/** How many options are drawn at once. Typing narrows the list down. */
const maxShown = 200;

/** A searchable list in a popover. The base of `SelectField` and `LinkField`. */
export function Combobox({
  id,
  options,
  selected,
  onToggle,
  onClear,
  onCreate,
  onOpenChange,
  multiple,
  singleLine,
  placeholder,
  loading,
  disabled,
  className,
}: Props) {
  const t = useTranslation();
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState('');

  const changeOpen = (next: boolean) => {
    setOpen(next);
    setSearch('');
    onOpenChange?.(next);
  };

  const byKey = new Map(options.map((option) => [option.key, option]));
  const chosen = selected.flatMap((key) => byKey.get(key) ?? []);

  const needle = search.trim().toLocaleLowerCase();
  const matches = needle
    ? options.filter((option) => option.title.toLocaleLowerCase().includes(needle))
    : options;
  const groups = new Map<string, ComboboxOption[]>();
  matches.slice(0, maxShown).forEach((option) => {
    const group = option.group ?? '';
    groups.set(group, [...(groups.get(group) ?? []), option]);
  });

  const created = search.trim();
  const canCreate = Boolean(onCreate && created && !byKey.has(created));

  const clearable = Boolean(onClear) && chosen.length > 0 && !disabled;
  const visible = singleLine ? chosen.slice(0, 1) : chosen;

  return (
    <Popover open={open} onOpenChange={changeOpen}>
      <div className={cn('relative', className)}>
        <PopoverTrigger
          id={id}
          type="button"
          role="combobox"
          aria-expanded={open}
          disabled={disabled}
          className={cn(
            'flex min-h-9 w-full items-center gap-1 rounded-md border border-input bg-card px-3 py-1 text-start text-base transition-colors outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/40 disabled:opacity-50 md:text-sm',
            clearable ? 'pe-15' : 'pe-9',
            multiple && chosen.length > 0 && 'ps-1.5',
            singleLine ? 'h-9 overflow-hidden' : 'flex-wrap',
          )}
        >
          {chosen.length === 0 && (
            <span className="truncate text-muted-foreground">{placeholder}</span>
          )}
          {!multiple && chosen[0] && <span className="truncate">{chosen[0].title}</span>}
          {multiple &&
            visible.map((option) => (
              <Badge key={option.key} className="min-w-0">
                <span className="truncate">{option.title}</span>
              </Badge>
            ))}
          {multiple && chosen.length > visible.length && (
            <Badge className="shrink-0">+{chosen.length - visible.length}</Badge>
          )}
        </PopoverTrigger>
        <div className="pointer-events-none absolute inset-y-0 end-2.5 flex items-center gap-1">
          {clearable && (
            <button
              type="button"
              aria-label={t('fleetClear')}
              className="pointer-events-auto -mx-1 rounded-sm p-1 text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
              onClick={onClear}
            >
              <XIcon className="size-4" />
            </button>
          )}
          <ChevronDownIcon className="size-4 opacity-50" />
        </div>
      </div>
      <PopoverContent align="start" className="w-(--radix-popover-trigger-width) min-w-56 p-0">
        <Command shouldFilter={false}>
          <CommandInput placeholder={t('sharedSearch')} value={search} onValueChange={setSearch} />
          <CommandList>
            {loading ? (
              <div className="flex flex-col gap-2 p-3">
                <Skeleton className="h-4" />
                <Skeleton className="h-4 w-2/3" />
              </div>
            ) : canCreate ? null : (
              <CommandEmpty>{t('sharedNoData')}</CommandEmpty>
            )}
            {[...groups].map(([group, items]) => (
              <CommandGroup key={group} heading={group || undefined}>
                {items.map((option) => (
                  <CommandItem
                    key={option.key}
                    value={option.key}
                    onSelect={() => {
                      onToggle(option.key);
                      if (!multiple) {
                        changeOpen(false);
                      }
                    }}
                  >
                    <span className="min-w-0 flex-1 truncate">{option.title}</span>
                    {option.hint && (
                      <span className="shrink-0 text-xs text-muted-foreground">{option.hint}</span>
                    )}
                    <CheckIcon
                      className={cn(!selected.includes(option.key) && 'invisible')}
                      aria-hidden
                    />
                  </CommandItem>
                ))}
              </CommandGroup>
            ))}
            {matches.length > maxShown && (
              <p className="px-3 pb-2 text-xs text-muted-foreground">
                +{matches.length - maxShown}
              </p>
            )}
            {canCreate && (
              <CommandGroup>
                <CommandItem
                  value={`create:${created}`}
                  onSelect={() => {
                    onCreate?.(created);
                    changeOpen(false);
                  }}
                >
                  <PlusIcon />
                  <span className="truncate">
                    {t('sharedAdd')} “{created}”
                  </span>
                </CommandItem>
              </CommandGroup>
            )}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
