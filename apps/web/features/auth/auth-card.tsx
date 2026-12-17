import type { Route } from "next";
import Link from "next/link";

export function AuthCard({
  title,
  description,
  children,
  footer,
}: {
  title: string;
  description?: React.ReactNode;
  children: React.ReactNode;
  footer?: { text: string; href: Route; label: string };
}) {
  return (
    <div className="w-full max-w-sm">
      <h1 className="text-title">{title}</h1>
      {description ? <p className="mt-1.5 text-ui text-muted-foreground">{description}</p> : null}
      <div className="mt-6">{children}</div>
      {footer ? (
        <p className="mt-6 text-ui text-muted-foreground">
          {footer.text}{" "}
          <Link
            href={footer.href}
            className="font-medium text-primary underline-offset-4 hover:underline"
          >
            {footer.label}
          </Link>
        </p>
      ) : null}
    </div>
  );
}
