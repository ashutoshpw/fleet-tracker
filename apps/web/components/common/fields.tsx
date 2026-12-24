'use client';

import { useId, useState, type ComponentProps, type ReactNode } from 'react';
import { EyeIcon, EyeOffIcon } from 'lucide-react';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';
import { IconButton } from './IconButton';

interface FieldProps {
  label: ReactNode;
  id: string;
  helperText?: ReactNode;
  error?: boolean;
  className?: string;
  children: ReactNode;
}

/** A label above a control, with an optional line of help below it. */
export function Field({ label, id, helperText, error, className, children }: FieldProps) {
  return (
    <div className={cn('flex min-w-0 flex-col gap-1.5', className)}>
      <Label htmlFor={id}>{label}</Label>
      {children}
      {helperText && (
        <p
          id={`${id}-help`}
          className={cn('text-xs text-muted-foreground', error && 'text-destructive')}
        >
          {helperText}
        </p>
      )}
    </div>
  );
}

interface CommonProps {
  label: ReactNode;
  helperText?: ReactNode;
  error?: boolean;
  /** Buttons inside the end of the field. */
  endAdornment?: ReactNode;
}

type TextFieldProps = CommonProps &
  Omit<ComponentProps<typeof Input>, 'onChange' | 'value'> & {
    value: string | number | null | undefined;
    onChange?: (value: string) => void;
  };

/** A text input. `onChange` gets the text and not the event. */
export function TextField({
  label,
  helperText,
  error,
  endAdornment,
  value,
  onChange,
  className,
  id,
  ...props
}: TextFieldProps) {
  const generatedId = useId();
  const inputId = id ?? generatedId;
  return (
    <Field label={label} id={inputId} helperText={helperText} error={error} className={className}>
      <div className="relative">
        <Input
          id={inputId}
          value={value ?? ''}
          onChange={(event) => onChange?.(event.target.value)}
          aria-invalid={error || undefined}
          aria-describedby={helperText ? `${inputId}-help` : undefined}
          className={cn(endAdornment && 'pe-10')}
          {...props}
        />
        {endAdornment && (
          <div className="absolute inset-y-0 end-1 flex items-center">{endAdornment}</div>
        )}
      </div>
    </Field>
  );
}

type NumberFieldProps = Omit<TextFieldProps, 'onChange' | 'type'> & {
  onChange: (value: number) => void;
};

/** A number input. An empty field counts as 0, as in the API. */
export function NumberField({ value, onChange, onBlur, ...props }: NumberFieldProps) {
  // What was typed stays as it is while it means the same number, so that a field can be emptied
  // and "-" or "1.0" is not replaced halfway.
  const [text, setText] = useState<string | null>(null);
  const shown = text !== null && Number(text) === Number(value ?? 0) ? text : value;
  return (
    <TextField
      type="number"
      step="any"
      value={shown}
      onChange={(next) => {
        setText(next);
        onChange(Number(next));
      }}
      onBlur={(event) => {
        setText(null);
        onBlur?.(event);
      }}
      {...props}
    />
  );
}

type TextAreaFieldProps = CommonProps &
  Omit<ComponentProps<typeof Textarea>, 'onChange' | 'value'> & {
    value: string | null | undefined;
    onChange: (value: string) => void;
  };

export function TextAreaField({
  label,
  helperText,
  error,
  value,
  onChange,
  className,
  endAdornment: _unused,
  ...props
}: TextAreaFieldProps) {
  const id = useId();
  return (
    <Field label={label} id={id} helperText={helperText} error={error} className={className}>
      <Textarea
        id={id}
        value={value ?? ''}
        onChange={(event) => onChange(event.target.value)}
        aria-invalid={error || undefined}
        {...props}
      />
    </Field>
  );
}

/** A password input with a button that shows what was typed. */
export function PasswordField(props: Omit<TextFieldProps, 'type' | 'endAdornment'>) {
  const t = useTranslation();
  const [visible, setVisible] = useState(false);
  return (
    <TextField
      {...props}
      type={visible ? 'text' : 'password'}
      endAdornment={
        <IconButton
          label={t(visible ? 'fleetHidePassword' : 'fleetShowPassword')}
          size="icon-xs"
          onClick={() => setVisible(!visible)}
        >
          {visible ? <EyeOffIcon /> : <EyeIcon />}
        </IconButton>
      }
    />
  );
}

interface CheckboxFieldProps {
  label: ReactNode;
  checked: boolean | null | undefined;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  className?: string;
}

export function CheckboxField({
  label,
  checked,
  onChange,
  disabled,
  className,
}: CheckboxFieldProps) {
  const id = useId();
  return (
    <div className={cn('flex min-h-8 items-center gap-2.5 pointer-coarse:min-h-10', className)}>
      <Checkbox
        id={id}
        checked={Boolean(checked)}
        onCheckedChange={(value) => onChange(value === true)}
        disabled={disabled}
      />
      <Label htmlFor={id} className="leading-snug font-normal">
        {label}
      </Label>
    </div>
  );
}

/** A switch for something that takes effect at once, such as a filter above a list. */
export function SwitchField({ label, checked, onChange, disabled, className }: CheckboxFieldProps) {
  const id = useId();
  return (
    <div className={cn('flex min-h-8 items-center gap-2.5 pointer-coarse:min-h-10', className)}>
      <Switch id={id} checked={Boolean(checked)} onCheckedChange={onChange} disabled={disabled} />
      <Label htmlFor={id} className="leading-snug font-normal">
        {label}
      </Label>
    </div>
  );
}

interface OptionFieldProps<T extends string> {
  label: ReactNode;
  value: T | null | undefined;
  onChange: (value: T) => void;
  options: readonly { value: T; label: string }[];
  placeholder?: string;
  helperText?: ReactNode;
  disabled?: boolean;
  className?: string;
}

/** A menu for a short, fixed list. Use `SelectField` when there can be many items. */
export function OptionField<T extends string>({
  label,
  value,
  onChange,
  options,
  placeholder,
  helperText,
  disabled,
  className,
}: OptionFieldProps<T>) {
  const id = useId();
  return (
    <Field label={label} id={id} helperText={helperText} className={className}>
      <Select value={value ?? ''} onValueChange={(next) => onChange(next as T)} disabled={disabled}>
        <SelectTrigger id={id}>
          <SelectValue placeholder={placeholder} />
        </SelectTrigger>
        <SelectContent>
          {options.map((option) => (
            <SelectItem key={option.value} value={option.value}>
              {option.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </Field>
  );
}
