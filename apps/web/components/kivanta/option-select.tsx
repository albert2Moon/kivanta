"use client";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

export interface Option {
  value: string;
  label: string;
  disabled?: boolean;
}

/** shadcn Select for a simple list of options (controlled; works with RHF Controller). */
export function OptionSelect({
  id,
  value,
  onValueChange,
  options,
  placeholder = "Select…",
  invalid,
  onBlur,
  disabled,
}: {
  id?: string;
  value: string;
  onValueChange: (value: string) => void;
  options: readonly Option[];
  placeholder?: string;
  invalid?: boolean;
  onBlur?: () => void;
  disabled?: boolean;
}) {
  return (
    <Select
      items={options.map((o) => ({ value: o.value, label: o.label }))}
      value={value || null}
      disabled={disabled}
      onValueChange={(v) => onValueChange((v as string | null) ?? "")}
    >
      <SelectTrigger id={id} aria-invalid={invalid || undefined} onBlur={onBlur} className="w-full">
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        {options.map((o) => (
          <SelectItem key={o.value} value={o.value} disabled={o.disabled}>
            {o.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
