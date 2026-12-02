export class TaskFolders extends Context.Service<TaskFolders, {
  /** Read the plan for a project. */
  readonly plan: (input: { readonly projectId: ProjectId }) => Effect.Effect<TaskFolderPlan | null, TaskFolderError>;
}>() {}
