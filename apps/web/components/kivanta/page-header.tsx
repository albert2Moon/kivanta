/** Page title (text-title) with an optional label beside it and actions on the right. */
export function PageHeader({
  title,
  description,
  actions,
  label,
}: {
  title: string;
  description?: React.ReactNode;
  actions?: React.ReactNode;
  label?: React.ReactNode;
}) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-title">{title}</h1>
          {label}
        </div>
        {description ? (
          <p className="mt-1 max-w-prose text-ui text-muted-foreground">{description}</p>
        ) : null}
      </div>
      {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
    </div>
  );
}
