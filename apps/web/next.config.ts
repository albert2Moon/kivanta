import { existsSync } from "node:fs";
import path from "node:path";

import type { NextConfig } from "next";

const securityHeaders = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=()" },
];

/**
 * Official network logos, dropped into public/networks/ as `mtn` and `airtel`
 * (.svg preferred, .png accepted). Found at build/start; until then the site
 * shows the network names in plain text.
 */
function networkLogo(name: string): string {
  for (const ext of ["svg", "png"]) {
    if (existsSync(path.join(import.meta.dirname, "public", "networks", `${name}.${ext}`))) {
      return `/networks/${name}.${ext}`;
    }
  }
  return "";
}

const nextConfig: NextConfig = {
  env: {
    NEXT_PUBLIC_MTN_LOGO: networkLogo("mtn"),
    NEXT_PUBLIC_AIRTEL_LOGO: networkLogo("airtel"),
  },
  // Self-contained server bundle for Docker; Vercel ignores this.
  output: "standalone",
  outputFileTracingRoot: path.join(import.meta.dirname, "../.."),
  transpilePackages: ["@kivanta/api-client"],
  poweredByHeader: false,
  typedRoutes: true,
  async redirects() {
    return [{ source: "/businesses", destination: "/payments", permanent: true }];
  },
  async headers() {
    return [{ source: "/:path*", headers: securityHeaders }];
  },
};

export default nextConfig;
