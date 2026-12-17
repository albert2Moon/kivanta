import { buttonVariants } from "@kivanta/ui";
import Link from "next/link";

export default function NotFound() {
  return (
    <main
      id="main"
      className="flex min-h-dvh flex-col items-center justify-center px-4 text-center"
    >
      <p className="font-mono text-ui text-muted-foreground">404</p>
      <h1 className="mt-2 text-title">Page not found</h1>
      <p className="mt-2 max-w-sm text-ui text-muted-foreground">
        The page does not exist, or you do not have access to it.
      </p>
      <Link href="/" className={buttonVariants({ variant: "outline", className: "mt-6" })}>
        Back to home
      </Link>
    </main>
  );
}
