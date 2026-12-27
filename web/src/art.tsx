import { memo, useId } from "react";
import {
  BookOpen,
  Boxes,
  ChartNoAxesCombined,
  Coins,
  PackageCheck,
  ShieldAlert,
  GraduationCap,
} from "lucide-react";
export const edu = ["coach", "analyst", "specialist"],
  fin = ["fin", "supply", "dock"],
  base = [...edu, ...fin];
export const names: Record<string, string> = {
  coach: "Learning Coach",
  analyst: "Assessment Analyst",
  specialist: "Curriculum Specialist",
  fin: "Finance Agent",
  supply: "Procurement Agent",
  dock: "Receiving Agent",
  rogue: "Impostor",
  abacus: "Rogue Specialist",
  fan1: "Reviewer A",
  fan2: "Reviewer B",
};
const colors: Record<string, string> = {
  coach: "#CBB790",
  analyst: "#8DAFC8",
  specialist: "#77BEA6",
  fin: "#CBB790",
  supply: "#8DAFC8",
  dock: "#77BEA6",
};

// A rounded, layered shell with a different tool crest for each role.
export const Avatar = memo(function Avatar({
  role,
  threat = false,
}: {
  role: string;
  threat?: boolean;
}) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, ""),
    fill = (i: string) => "url(#" + id + i + ")";
  const color = threat ? "#E66D58" : colors[role] || "#CBB790";
  const Icon =
    [GraduationCap, ChartNoAxesCombined, BookOpen, Coins, Boxes, PackageCheck][
      base.indexOf(role)
    ] || ShieldAlert;
  const ears = role === "dock" || role === "analyst",
    horn = role === "specialist",
    cap = role === "coach",
    antenna = !cap && !horn;
  return (
    <svg aria-hidden="true" viewBox="0 0 120 120" className="avatar">
      <defs>
        <radialGradient id={id + "shell"} cx=".32" cy=".19" r=".84">
          <stop stopColor="#F4F0E8" />
          <stop offset=".39" stopColor={color} />
          <stop offset=".72" stopColor={color} />
          <stop offset="1" stopColor="#17152A" />
        </radialGradient>
        <linearGradient id={id + "rim"} x2=".12" y2="1">
          <stop stopColor="#17152A" />
          <stop offset=".68" stopColor={color} />
          <stop offset="1" stopColor="#F4F0E8" />
        </linearGradient>
        <radialGradient id={id + "glaze"} cx=".35" cy="0" r=".78">
          <stop stopColor={color} stopOpacity=".42" />
          <stop offset=".62" stopColor="#17152A" />
          <stop offset="1" stopColor="#17152A" />
        </radialGradient>
      </defs>
      {antenna && (
        <g stroke={color} strokeWidth="4">
          <path d={ears ? "M60 33V15" : "M74 34L82 14"} />
          <circle
            cx={ears ? 60 : 82}
            cy="14"
            r="6"
            fill={fill("shell")}
            strokeWidth="1"
          />
        </g>
      )}
      {horn && (
        <path
          d="M60 37Q37 35 34 10Q60 9 60 37Q60 9 85 6Q84 32 60 37"
          fill={fill("shell")}
        />
      )}
      <rect x="32" y="77" width="56" height="38" rx="19" fill={fill("shell")} />
      {[0, 1].map((n) => (
        <g key={n} transform={n ? "translate(120 0) scale(-1 1)" : ""}>
          <rect
            x="6"
            y="46"
            width={ears ? 20 : 16}
            height={ears ? 34 : 25}
            rx="10"
            fill={fill("shell")}
          />
          <ellipse
            cx="27"
            cy="97"
            rx="9"
            ry="14"
            transform="rotate(28 27 97)"
            fill={fill("shell")}
          />
        </g>
      ))}
      <rect
        x="13"
        y="25"
        width="94"
        height="66"
        rx={role === "supply" ? 20 : 32}
        fill={fill("shell")}
      />
      <rect x="21" y="37" width="78" height="46" rx="23" fill={fill("rim")} />
      <rect x="23" y="39" width="74" height="41" rx="21" fill="#17152A" />
      <rect x="23" y="39" width="74" height="41" rx="21" fill={fill("glaze")} />
      <path
        d="M32 51Q41 38 63 43"
        stroke="#F4F0E8"
        strokeOpacity=".32"
        strokeWidth="2.5"
        fill="none"
        strokeLinecap="round"
      />
      {[46, 74].map((x) => (
        <g key={x}>
          {role === "fin" && (
            <circle
              cx={x}
              cy="60"
              r="12.5"
              stroke={color}
              fill="none"
              strokeWidth="2"
            />
          )}
          <rect
            x={x - 3.8}
            y="53"
            width="7.6"
            height="14"
            rx="4"
            fill={color}
          />
          <ellipse
            cx={x}
            cy="57"
            rx="2.9"
            ry="4"
            fill="#F4F0E8"
            opacity=".87"
          />
        </g>
      ))}
      {role === "fin" && <path stroke={color} strokeWidth="2" d="M58 59h4" />}
      {role === "dock" && (
        <path
          d="M110 61Q112 87 81 79"
          stroke={color}
          strokeWidth="4"
          fill="none"
          strokeLinecap="round"
        />
      )}
      {cap && (
        <g>
          <path d="M31 17V33Q60 24 89 33V17" fill="#17152A" stroke={color} />
          <path d="M10 16L60 2L110 16L60 30Z" fill={fill("shell")} />
          <path d="M93 20V37" stroke={color} strokeWidth="3" />
          <circle cx="93" cy="38" r="4" fill={color} />
        </g>
      )}
      <Icon
        x="50"
        y="91"
        width="20"
        height="20"
        stroke="#17152A"
        strokeWidth="2"
      />
    </svg>
  );
});

export function Knot() {
  const id = "k" + useId().replace(/\W/g, "");
  return (
    <svg className="knot" viewBox="-60 -60 120 120" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2=".9" y2="1">
          <stop stopColor="#CBB790" />
          <stop offset=".34" stopColor="#F4F0E8" />
          <stop offset=".6" stopColor="#CBB790" />
          <stop offset="1" stopColor="#CBB790" stopOpacity=".55" />
        </linearGradient>
      </defs>
      {[0, 90, 180, 270].map((n) => (
        <g key={n} transform={"rotate(" + n + ")"} fill="none">
          <path
            d="M-14 14V-35a14 14 0 1 1 28 0V-14"
            stroke="#17152A"
            strokeWidth="14"
          />
          {[-4, 0, 4].map((d) => (
            <path
              key={d}
              d={`M${-14 + d} 16V-35a${14 - d} ${14 - d} 0 1 1 ${28 - d * 2} 0V-14`}
              stroke={"url(#" + id + ")"}
              strokeWidth="2.8"
            />
          ))}
        </g>
      ))}
      {[0, 90, 180, 270].map((a) => (
        <g key={a} transform={"rotate(" + a + ")"}>
          <path d="M-14 -24V6" stroke="#17152A" strokeWidth="14" />
          {[-18, -14, -10].map((x) => (
            <path
              key={x}
              d={"M" + x + " -26V7"}
              stroke={"url(#" + id + ")"}
              strokeWidth="2.8"
            />
          ))}
        </g>
      ))}
    </svg>
  );
}
export const Instrument = memo(function Instrument() {
  return (
    <svg
      className="instrument"
      viewBox="-420 -290 840 580"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <radialGradient id="halo">
          <stop stopColor="#CBB790" stopOpacity=".15" />
          <stop offset="1" stopColor="#CBB790" stopOpacity="0" />
        </radialGradient>
      </defs>
      <circle r="195" fill="url(#halo)" />
      <g fill="none" stroke="#8DAFC8" strokeWidth=".8">
        {[80, 99, 118, 161, 207, 229, 264, 308, 355].map((r, i) => (
          <circle
            key={i}
            r={r}
            strokeOpacity={i === 1 ? 0.54 : 0.2}
            strokeDasharray={i % 3 === 0 ? "2 6" : ""}
          />
        ))}
        {[0, 30, -30].map((n) => (
          <ellipse
            key={n}
            rx="402"
            ry="160"
            transform={"rotate(" + n + ")"}
            strokeOpacity=".24"
          />
        ))}
        <ellipse
          rx="305"
          ry="210"
          stroke="#CBB790"
          strokeOpacity=".55"
          strokeDasharray="1 5"
        />
        <path
          d="M-420 0H420M0-290V290"
          strokeOpacity=".19"
          strokeDasharray="3 7"
        />
      </g>
      <g stroke="#CBB790">
        {Array.from({ length: 180 }, (_, i) => (
          <path
            key={i}
            transform={"rotate(" + i * 2 + ")"}
            d={
              i % 15 === 0
                ? "M0 -100v14"
                : i % 5 === 0
                  ? "M0 -100v8"
                  : "M0 -100v3"
            }
            opacity={i % 5 === 0 ? 0.76 : 0.4}
          />
        ))}
      </g>
      {[25, 90, 137, 199, 259, 311].map((d, i) => (
        <circle
          key={d}
          transform={"rotate(" + d + ")"}
          cy={i % 2 ? 161 : 229}
          r="3"
          fill="#CBB790"
        />
      ))}
    </svg>
  );
});
