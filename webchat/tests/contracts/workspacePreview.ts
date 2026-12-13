// Compile-time check only: the synthetic file supplies the host's read side.
// Its fixture and staging functions are not part of the panel interface.
import type {
  WorkspacePreviewAccess, WorkspacePreviewEntry, WorkspacePreviewReader,
} from "../../src/workspacePreview";
import type { syntheticUtf8File } from "./workspaceUtf8";

type Boundary = ReturnType<typeof syntheticUtf8File>["boundary"];
type MatchesReader<T extends WorkspacePreviewReader> = T;
export type SyntheticPreviewReader = MatchesReader<Pick<Boundary, "open" | "editorText">>;
export type PreviewEntry = Readonly<{
  row: WorkspacePreviewEntry["row"];
  acquire: () => Promise<WorkspacePreviewAccess>;
}>;
