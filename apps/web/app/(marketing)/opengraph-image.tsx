import { ImageResponse } from "next/og";

// Link preview for every marketing page (WhatsApp, X, LinkedIn). Generated at
// build time from tokens' hex values (Nile #0F5F57, Mist #F4F6F5, Graphite #1B1F1E).
export const alt = "Kivanta: get paid with MTN and Airtel mobile money";
export const size = { width: 1200, height: 630 };
export const contentType = "image/png";

export default function OpengraphImage() {
  return new ImageResponse(
    <div
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        padding: 80,
        background: "#F4F6F5",
        color: "#1B1F1E",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 20 }}>
        <div
          style={{
            width: 64,
            height: 64,
            borderRadius: 12,
            background: "#0F5F57",
            color: "#FFFFFF",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: 40,
            fontWeight: 600,
          }}
        >
          K
        </div>
        <div style={{ fontSize: 40, fontWeight: 600 }}>Kivanta</div>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 24 }}>
        <div style={{ fontSize: 68, fontWeight: 600, lineHeight: 1.1, maxWidth: 900 }}>
          Get paid with MTN and Airtel mobile money
        </div>
        <div style={{ fontSize: 32, color: "#5B6461", maxWidth: 940 }}>
          Payment links, QR codes and invoices. Both networks in one dashboard.
        </div>
      </div>
      <div style={{ fontSize: 26, color: "#5B6461" }}>Kampala, Uganda. Early access.</div>
    </div>,
    size,
  );
}
