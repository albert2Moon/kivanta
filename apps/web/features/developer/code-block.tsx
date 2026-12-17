/** Dark code surface, used in both light and dark mode (design system, developer workspace). */
export function CodeBlock({ method, children }: { method?: string; children: string }) {
  return (
    <div className="grid min-w-0 gap-2 rounded-lg bg-graphite-900 p-4 text-graphite-100">
      {method ? (
        <span className="w-fit rounded-md border border-graphite-700 px-2 py-0.5 font-mono text-code text-graphite-300">
          {method}
        </span>
      ) : null}
      <pre className="min-w-0 overflow-x-auto font-mono text-code">
        <code>{children}</code>
      </pre>
    </div>
  );
}
