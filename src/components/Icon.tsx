import { ICONS } from "../lib/iconset";

/** Иконка: "lucide:Имя", data:URL картинки или эмодзи. */
export function Icon({ icon, size = 20, stroke = 1.8, className }: { icon?: string; size?: number; stroke?: number; className?: string }) {
  if (!icon) return null;
  if (icon.startsWith("data:") || icon.startsWith("http") || icon.startsWith("asset:")) {
    return <img src={icon} width={size} height={size} className={className} style={{ objectFit: "contain" }} draggable={false} alt="" />;
  }
  if (icon.startsWith("lucide:")) {
    const C = ICONS[icon.slice(7)];
    if (C) return <C size={size} strokeWidth={stroke} className={className} />;
    return null;
  }
  return (
    <span className={className} style={{ fontSize: size * 0.9, lineHeight: 1, width: size, textAlign: "center", display: "inline-block" }}>
      {icon}
    </span>
  );
}

export function L({ name, size = 18, stroke = 1.8 }: { name: string; size?: number; stroke?: number }) {
  const C = ICONS[name];
  return C ? <C size={size} strokeWidth={stroke} /> : null;
}
