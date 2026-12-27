import React from "react";

interface OutlineIconProps {
  name: string;
  color?: string;
  className?: string;
}

export const FOLDER_ICON_KEYS = [
  "folder",
  "film",
  "mountain",
  "playBox",
  "photos",
  "book",
  "lamp",
  "nib",
  "layers",
  "tray",
  "slides",
  "person",
  "cube3d",
  "audio",
];

export const FOLDER_COLORS = [
  "#f59e0b",
  "#4ade80",
  "#60a5fa",
  "#a78bfa",
  "#ec4899",
  "#f87171",
  "#22d3ee",
];

export const OutlineIcon: React.FC<OutlineIconProps> = ({
  name,
  color = "currentColor",
  className = "w-4 h-4",
}) => {
  const renderPaths = () => {
    switch (name) {
      case "film":
        return (
          <>
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <line x1="7" y1="4" x2="7" y2="20" />
            <line x1="17" y1="4" x2="17" y2="20" />
            <line x1="3" y1="9" x2="7" y2="9" />
            <line x1="3" y1="15" x2="7" y2="15" />
            <line x1="17" y1="9" x2="21" y2="9" />
            <line x1="17" y1="15" x2="21" y2="15" />
          </>
        );
      case "bookOpen":
        return (
          <>
            <path d="M2 5.5A2.5 2.5 0 0 1 4.5 3H10a2 2 0 0 1 2 2v14a2 2 0 0 0-2-2H4.5A2.5 2.5 0 0 0 2 19.5v-14Z" />
            <path d="M22 5.5A2.5 2.5 0 0 0 19.5 3H14a2 2 0 0 0-2 2v14a2 2 0 0 1 2-2h5.5a2.5 2.5 0 0 1 2.5 2.5v-14Z" />
          </>
        );
      case "mountain":
        return <path d="m3 18 6-11 4 7 3-4 5 8H3Z" strokeLinejoin="round" />;
      case "playBox":
        return (
          <>
            <rect x="3" y="4" width="18" height="16" rx="2.5" />
            <polygon points="10,9 15.5,12 10,15" strokeLinejoin="round" />
          </>
        );
      case "photos":
        return (
          <>
            <rect x="3" y="6" width="14" height="12" rx="2" />
            <path d="M7 6V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-1" />
            <circle cx="7.5" cy="10" r="1.2" />
            <path d="m4 16 4-3.5 3 2.5 2.5-2 3.5 3" />
          </>
        );
      case "book":
        return (
          <>
            <path d="M5 4.5A2.5 2.5 0 0 1 7.5 2H19v18H7.5A2.5 2.5 0 0 0 5 22V4.5Z" />
            <path d="M14 2v7l-2-1.5L10 9V2" />
          </>
        );
      case "lamp":
        return (
          <>
            <path d="M7 11h10l-1.5-6h-7L7 11Z" strokeLinejoin="round" />
            <line x1="12" y1="11" x2="12" y2="19" />
            <path d="M8.5 19h7" strokeLinecap="round" />
          </>
        );
      case "nib":
        return (
          <>
            <path d="m12 19 7-7 3 3-7 7-3-3Z" />
            <path d="m18 13-1.5-7.5L2 2l3.5 14.5L13 18l5-5Z" />
            <circle cx="11" cy="11" r="1.5" />
          </>
        );
      case "layers":
        return (
          <>
            <polygon points="12 3 21 8 12 13 3 8 12 3" strokeLinejoin="round" />
            <polyline points="3 12.5 12 17.5 21 12.5" strokeLinejoin="round" />
            <polyline points="3 17 12 22 21 17" strokeLinejoin="round" />
          </>
        );
      case "tray":
        return (
          <>
            <path d="M4 13V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v7" />
            <path
              d="M4 13h4.5l1.5 2.5h4l1.5-2.5H20v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-5Z"
              strokeLinejoin="round"
            />
          </>
        );
      case "slides":
        return (
          <>
            <rect x="4" y="6" width="13" height="13" rx="2" />
            <path d="M9 6V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-1" />
            <path d="m10 14 4-4m0 0h-3m3 0v3" strokeLinecap="round" strokeLinejoin="round" />
          </>
        );
      case "person":
        return (
          <>
            <circle cx="12" cy="8" r="4" />
            <path d="M5 20a7 7 0 0 1 14 0" strokeLinecap="round" />
          </>
        );
      case "cube3d":
        return (
          <>
            <path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3Z" strokeLinejoin="round" />
            <path d="M12 12 4 7.5M12 12l8-4.5M12 12v9" />
          </>
        );
      case "audio":
        return <path d="M5 10v4M9 6v12M13 8v8M17 5v14M21 10v4" strokeLinecap="round" />;
      case "gridAll":
        return (
          <>
            <rect x="3" y="3" width="7" height="7" rx="1.5" />
            <rect x="14" y="3" width="7" height="7" rx="1.5" />
            <rect x="3" y="14" width="7" height="7" rx="1.5" />
            <rect x="14" y="14" width="7" height="7" rx="1.5" />
          </>
        );
      default:
        return (
          <path d="M3 6.5A2.5 2.5 0 0 1 5.5 4H10l2 2h6.5A2.5 2.5 0 0 1 21 8.5v9a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11Z" />
        );
    }
  };

  return (
    <svg
      className={`${className} shrink-0`}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth="1.65"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {renderPaths()}
    </svg>
  );
};
