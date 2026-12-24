// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useState, type ReactNode } from 'react';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { Combobox } from './Combobox';
import { Field } from './fields';

type Key = string | number;

interface BaseProps<T> {
  label: ReactNode;
  /** The items to choose from. Give either this or `endpoint`. */
  data?: readonly T[];
  /** An API path without the leading `/api/`, such as `groups`. */
  endpoint?: string;
  /** Default: `item.id`. */
  keyGetter?: (item: T) => Key;
  /** Default: `item.name`. */
  titleGetter?: (item: T) => string;
  helperText?: ReactNode;
  placeholder?: ReactNode;
  disabled?: boolean;
  className?: string;
}

interface SingleProps<T, K extends Key> extends BaseProps<T> {
  multiple?: false;
  value: K | null | undefined;
  /** Gets null when the choice is cleared. Traccar stores 0 for "no group" and the like. */
  onChange: (value: K | null) => void;
  /** Whether the choice can be cleared. Default: true. */
  clearable?: boolean;
}

interface MultipleProps<T, K extends Key> extends BaseProps<T> {
  multiple: true;
  value: readonly K[] | null | undefined;
  onChange: (value: K[]) => void;
  singleLine?: boolean;
  /** The key of an "everything" item, which cannot be combined with other items. */
  allValue?: K;
}

type Props<T, K extends Key> = SingleProps<T, K> | MultipleProps<T, K>;

const defaultKey = (item: unknown): Key => (item as { id: Key }).id;
const defaultTitle = (item: unknown): string => (item as { name: string }).name;

/** Works out the next selection when `allValue` cannot stand next to other items. */
export const toggleValue = <K extends Key>(previous: readonly K[], key: K, allValue?: K): K[] => {
  if (previous.includes(key)) {
    return previous.filter((it) => it !== key);
  }
  if (allValue !== undefined) {
    return key === allValue ? [allValue] : [...previous.filter((it) => it !== allValue), key];
  }
  return [...previous, key];
};

/** Chooses one or several items out of a list that can be searched. */
export function SelectField<T, K extends Key = number>(props: Props<T, K>) {
  const {
    label,
    data,
    endpoint,
    keyGetter = defaultKey,
    titleGetter = defaultTitle,
    helperText,
    placeholder,
    disabled,
    className,
  } = props;
  const id = useId();
  const [loaded, setLoaded] = useState<readonly T[]>();

  useAsyncTask(
    async ({ signal }) => {
      if (endpoint) {
        setLoaded(await api.json<T[]>(endpoint, { signal }));
      }
    },
    [endpoint],
  );

  const items = data ?? loaded;
  const keys = new Map(
    (items ?? []).map((item) => [String(keyGetter(item)), keyGetter(item) as K]),
  );
  const options = (items ?? []).map((item) => ({
    key: String(keyGetter(item)),
    title: titleGetter(item),
  }));

  const onToggle = (text: string) => {
    const key = keys.get(text);
    if (key === undefined) {
      return;
    }
    if (props.multiple) {
      props.onChange(toggleValue(props.value ?? [], key, props.allValue));
    } else {
      props.onChange(key);
    }
  };

  const selected = props.multiple
    ? (props.value ?? []).map(String)
    : props.value == null
      ? []
      : [String(props.value)];

  const clearable = props.multiple || props.clearable !== false;

  return (
    <Field label={label} id={id} helperText={helperText} className={className}>
      <Combobox
        id={id}
        options={options}
        selected={selected}
        onToggle={onToggle}
        onClear={
          clearable ? () => (props.multiple ? props.onChange([]) : props.onChange(null)) : undefined
        }
        multiple={props.multiple}
        singleLine={props.multiple && props.singleLine}
        placeholder={placeholder}
        loading={!items}
        disabled={disabled}
      />
    </Field>
  );
}
