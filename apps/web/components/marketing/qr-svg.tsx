import QRCode from "qrcode";

/**
 * A real, scannable QR code drawn on the server as SVG: one path of dark
 * modules on a light quiet zone, so it scans in dark mode too.
 */
export function QrSvg({ value, className }: { value: string; className?: string }) {
  const { modules } = QRCode.create(value, { errorCorrectionLevel: "M" });
  const margin = 3;
  const size = modules.size + margin * 2;
  let d = "";
  for (let y = 0; y < modules.size; y++) {
    for (let x = 0; x < modules.size; x++) {
      if (modules.data[y * modules.size + x]) d += `M${x + margin} ${y + margin}h1v1h-1z`;
    }
  }
  return (
    <svg
      viewBox={`0 0 ${size} ${size}`}
      className={className}
      shapeRendering="crispEdges"
      aria-hidden
    >
      <rect width={size} height={size} className="fill-graphite-50" />
      <path d={d} className="fill-graphite-950" />
    </svg>
  );
}
