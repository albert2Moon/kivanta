"use client";

import type { Project } from "@kivanta/api-client";

import { OptionSelect } from "@/components/kivanta/option-select";

/** Chooses which project a page shows. Archived projects stay listed for their history. */
export function ProjectPicker({
  projects,
  value,
  onValueChange,
}: {
  projects: Project[];
  value: string;
  onValueChange: (id: string) => void;
}) {
  return (
    <OptionSelect
      id="project"
      value={value}
      onValueChange={onValueChange}
      options={projects.map((p) => ({
        value: p.id,
        label: p.status === "archived" ? `${p.name} (archived)` : p.name,
      }))}
    />
  );
}
