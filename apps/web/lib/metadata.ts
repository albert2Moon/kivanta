import type { Metadata } from "next";

import { siteUrl } from "@/lib/site";

/**
 * Title, description and link previews (Open Graph and Twitter) for a public
 * page, so links shared on WhatsApp show the right title and text. The
 * 1200×630 image comes from app/(marketing)/opengraph-image.tsx.
 */
export function pageMetadata({
  title,
  description,
  path,
  absoluteTitle = false,
}: {
  title: string;
  description: string;
  path: string;
  /** Use the title as is, without " · Kivanta". */
  absoluteTitle?: boolean;
}): Metadata {
  const full = absoluteTitle ? title : `${title} · Kivanta`;
  return {
    metadataBase: new URL(siteUrl),
    title: absoluteTitle ? { absolute: title } : title,
    description,
    alternates: { canonical: path },
    openGraph: {
      type: "website",
      siteName: "Kivanta",
      locale: "en_UG",
      url: path,
      title: full,
      description,
    },
    twitter: { card: "summary_large_image", title: full, description },
  };
}
