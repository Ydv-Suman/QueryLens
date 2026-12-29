import { DB_TYPE_INFO } from "../types";

// Keep SVGs as local files. The desktop content security policy excludes data URLs.
const logos = import.meta.glob<string>("../assets/db-icons/*.svg", {
  eager: true,
  import: "default",
  query: "?no-inline",
});

interface Props {
  dbType: string;
  size?: number;
}

export function DbIcon(props: Props) {
  const size = () => props.size ?? 20;
  const icon = () => {
    const key = props.dbType === "pgvector" ? "postgresql" : props.dbType;
    return logos[`../assets/db-icons/${key}.svg`];
  };

  return (
    <span class="db-icon-svg" data-db={props.dbType}>
      {icon() ? (
        <img src={icon()} width={size()} height={size()} alt={DB_TYPE_INFO[props.dbType]?.label ?? props.dbType} />
      ) : (
        <svg viewBox="0 0 24 24" width={size()} height={size()} fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
          <ellipse cx="12" cy="5" rx="9" ry="3" />
          <path d="M3 5v14a9 3 0 0 0 18 0V5M3 12a9 3 0 0 0 18 0" />
        </svg>
      )}
    </span>
  );
}
