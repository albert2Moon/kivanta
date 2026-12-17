/** Hatched gold band across the top of the shell when the environment is test. */
export function TestBand() {
  return <div className="test-band" role="presentation" />;
}

/** "Test data" label shown beside page titles in test mode. Gold is used for nothing else. */
export function TestDataLabel({ children = "Test data" }: { children?: React.ReactNode }) {
  return (
    <span className="inline-flex h-5 items-center rounded-md border border-test-border bg-test-soft px-2 text-caption text-test-soft-foreground">
      {children}
    </span>
  );
}
