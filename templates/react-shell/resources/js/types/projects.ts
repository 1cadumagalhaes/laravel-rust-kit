/**
 * Inertia page prop contracts for the replaceable sample `projects` module.
 *
 * Matches `templates/react-shell/src/modules/projects.rs` verbatim (camelCase).
 */
export type ProjectStatus = 'active' | 'archived';

export interface ProjectDto {
  id: string;
  accountId: string;
  name: string;
  description: string | null;
  status: string;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectsIndexPageProps {
  projects: ProjectDto[];
  canManage: boolean;
}
