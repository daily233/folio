import type { FolderNode } from "../types/vault";

export interface FlatFolder extends FolderNode {
  depth: number;
}

export function findFolderNode(
  id: string,
  nodes: FolderNode[],
  trail: FolderNode[] = [],
): { node: FolderNode; trail: FolderNode[] } | null {
  for (const n of nodes) {
    const nextTrail = [...trail, n];
    if (n.id === id) return { node: n, trail: nextTrail };
    if (n.children.length > 0) {
      const hit = findFolderNode(id, n.children, nextTrail);
      if (hit) return hit;
    }
  }
  return null;
}

export function collectSubtreeIds(node: FolderNode): string[] {
  let ids = [node.id];
  for (const child of node.children) {
    ids = ids.concat(collectSubtreeIds(child));
  }
  return ids;
}

export function flattenFolders(nodes: FolderNode[], depth = 0): FlatFolder[] {
  let out: FlatFolder[] = [];
  for (const n of nodes) {
    out.push({ ...n, depth });
    if (n.children.length > 0) {
      out = out.concat(flattenFolders(n.children, depth + 1));
    }
  }
  return out;
}

export function getFolderPathParts(folderId: string, tree: FolderNode[]): string[] {
  if (!folderId) return [];
  const hit = findFolderNode(folderId, tree);
  return hit ? hit.trail.map((x) => x.name) : [];
}
