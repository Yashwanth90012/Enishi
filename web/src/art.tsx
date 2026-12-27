import { memo, useId } from "react";
import {
  BookOpen,
  Boxes,
  ChartNoAxesCombined,
  Coins,
  PackageCheck,
  ShieldAlert,
  GraduationCap,
  Cpu,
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

// Warm tactile clay palette suited for porcelain / pearl-white surfaces.
const clayColors: Record<string, [string, string]> = {
  coach: ["#DFC38F", "#9E7D47"],
  analyst: ["#8EB3CE", "#3C6E91"],
  specialist: ["#7FC2AE", "#1F7A61"],
  fin: ["#DFC38F", "#9E7D47"],
  supply: ["#8EB3CE", "#3C6E91"],
  dock: ["#7FC2AE", "#1F7A61"],
};

function hashPalette(role: string): [string, string] {
  if (clayColors[role]) return clayColors[role];
  const palettes: [string, string][] = [
    ["#8EB3CE", "#3C6E91"],
    ["#7FC2AE", "#1F7A61"],
    ["#DFC38F", "#9E7D47"],
  ];
  let sum = 0;
  for (let i = 0; i < role.length; i++) sum += role.charCodeAt(i);
  return palettes[sum % palettes.length];
}

// Tactile ceramic-clay agent miniature with glossy visor and role crest.
export const Avatar = memo(function Avatar({
  role,
  threat = false,
}: {
  role: string;
  threat?: boolean;
}) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, ""),
    fill = (i: string) => "url(#" + id + i + ")";
  const [light, deep] = threat ? ["#E38C80", "#A93B2D"] : hashPalette(role);
  const Icon =
    base.indexOf(role) >= 0
      ? [GraduationCap, ChartNoAxesCombined, BookOpen, Coins, Boxes, PackageCheck][
          base.indexOf(role)
        ]
      : role.startsWith("ext-")
        ? Cpu
        : ShieldAlert;
  const ears = role === "dock" || role === "analyst",
    horn = role === "specialist",
    cap = role === "coach",
    antenna = !cap && !horn;
  return (
    <svg aria-hidden="true" viewBox="0 0 120 120" className="avatar">
      <defs>
        <radialGradient id={id + "clay"} cx=".32" cy=".22" r=".82">
          <stop stopColor="#FFFFFF" />
          <stop offset=".28" stopColor={light} />
          <stop offset=".78" stopColor={deep} />
          <stop offset="1" stopColor="#1E202B" />
        </radialGradient>
        <linearGradient id={id + "rim"} x2=".15" y2="1">
          <stop stopColor="#FFFFFF" stopOpacity=".9" />
          <stop offset=".55" stopColor={light} />
          <stop offset="1" stopColor={deep} />
        </linearGradient>
        <radialGradient id={id + "visor"} cx=".35" cy=".15" r=".9">
          <stop stopColor="#353B4E" />
          <stop offset=".72" stopColor="#1B1E29" />
          <stop offset="1" stopColor="#12141C" />
        </radialGradient>
      </defs>
      {antenna && (
        <g stroke={deep} strokeWidth="4" strokeLinecap="round">
          <path d={ears ? "M60 33V16" : "M74 34L82 15"} />
          <circle
            cx={ears ? 60 : 82}
            cy="14"
            r="6.2"
            fill={fill("clay")}
            stroke="#FFFFFF"
            strokeWidth="1.2"
          />
        </g>
      )}
      {horn && (
        <path
          d="M60 37Q37 35 34 10Q60 9 60 37Q60 9 85 6Q84 32 60 37"
          fill={fill("clay")}
        />
      )}
      <rect x="32" y="77" width="56" height="38" rx="19" fill={fill("clay")} />
      {[0, 1].map((n) => (
        <g key={n} transform={n ? "translate(120 0) scale(-1 1)" : ""}>
          <rect
            x="7"
            y="46"
            width={ears ? 19 : 15}
            height={ears ? 33 : 24}
            rx="9"
            fill={fill("clay")}
          />
          <ellipse
            cx="28"
            cy="97"
            rx="9"
            ry="13"
            transform="rotate(26 28 97)"
            fill={fill("clay")}
          />
        </g>
      ))}
      <rect
        x="14"
        y="25"
        width="92"
        height="65"
        rx={role === "supply" ? 21 : 31}
        fill={fill("clay")}
      />
      <rect x="21" y="37" width="78" height="45" rx="22" fill={fill("rim")} />
      <rect x="24" y="40" width="72" height="39" rx="19" fill={fill("visor")} />
      <path
        d="M33 50Q44 39 66 44"
        stroke="#FFFFFF"
        strokeOpacity=".42"
        strokeWidth="2.4"
        fill="none"
        strokeLinecap="round"
      />
      {[46, 74].map((x) => (
        <g key={x}>
          {role === "fin" && (
            <circle
              cx={x}
              cy="60"
              r="12"
              stroke={light}
              fill="none"
              strokeWidth="2"
            />
          )}
          <rect
            x={x - 3.6}
            y="53"
            width="7.2"
            height="13.5"
            rx="3.6"
            fill={light}
          />
          <ellipse
            cx={x}
            cy="56.5"
            rx="2.6"
            ry="3.6"
            fill="#FFFFFF"
            opacity=".9"
          />
        </g>
      ))}
      {role === "fin" && <path stroke={light} strokeWidth="2" d="M58 59h4" />}
      {role === "dock" && (
        <path
          d="M108 61Q110 86 80 79"
          stroke={deep}
          strokeWidth="3.8"
          fill="none"
          strokeLinecap="round"
        />
      )}
      {cap && (
        <g>
          <path d="M31 17V32Q60 24 89 32V17" fill="#1E202B" stroke={light} />
          <path d="M10 16L60 2L110 16L60 30Z" fill={fill("clay")} />
          <path d="M93 20V37" stroke={deep} strokeWidth="3" />
          <circle cx="93" cy="38" r="4" fill={deep} />
        </g>
      )}
      <Icon
        x="50"
        y="91"
        width="20"
        height="20"
        stroke="#FFFFFF"
        strokeWidth="2.1"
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
          <stop stopColor="#8F6F3D" />
          <stop offset=".34" stopColor="#E6D2AE" />
          <stop offset=".62" stopColor="#B8965E" />
          <stop offset="1" stopColor="#7C5E31" />
        </linearGradient>
      </defs>
      {[0, 90, 180, 270].map((n) => (
        <g key={n} transform={"rotate(" + n + ")"} fill="none">
          <path
            d="M-14 14V-35a14 14 0 1 1 28 0V-14"
            stroke="#F6F8FB"
            strokeWidth="15"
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
          <path d="M-14 -24V6" stroke="#F6F8FB" strokeWidth="15" />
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
      preserveAspectRatio="xMidYMid meet"
      aria-hidden="true"
    >
      <defs>
        <radialGradient id="haloLight">
          <stop stopColor="#B8965E" stopOpacity=".14" />
          <stop offset="1" stopColor="#B8965E" stopOpacity="0" />
        </radialGradient>
      </defs>
      <circle r="190" fill="url(#haloLight)" />
      <g fill="none" stroke="#3C6E91" strokeWidth=".9">
        {[82, 102, 128, 168, 212, 248, 290].map((r, i) => (
          <circle
            key={i}
            r={r}
            strokeOpacity={i === 1 ? 0.36 : 0.14}
            strokeDasharray={i % 3 === 0 ? "2 6" : ""}
          />
        ))}
        {[0, 30, -30].map((n) => (
          <ellipse
            key={n}
            rx="380"
            ry="152"
            transform={"rotate(" + n + ")"}
            strokeOpacity=".16"
          />
        ))}
        <ellipse
          rx="295"
          ry="198"
          stroke="#9E7D47"
          strokeOpacity=".36"
          strokeDasharray="1 5"
        />
        <path
          d="M-420 0H420M0-290V290"
          strokeOpacity=".12"
          strokeDasharray="3 7"
        />
      </g>
      <g stroke="#9E7D47">
        {Array.from({ length: 180 }, (_, i) => (
          <path
            key={i}
            transform={"rotate(" + i * 2 + ")"}
            d={
              i % 15 === 0
                ? "M0 -102v12"
                : i % 5 === 0
                  ? "M0 -102v7"
                  : "M0 -102v3"
            }
            opacity={i % 5 === 0 ? 0.56 : 0.25}
          />
        ))}
      </g>
      {[25, 90, 137, 199, 259, 311].map((d, i) => (
        <circle
          key={d}
          transform={"rotate(" + d + ")"}
          cy={i % 2 ? 168 : 248}
          r="2.8"
          fill="#B8965E"
          opacity=".65"
        />
      ))}
    </svg>
  );
});
