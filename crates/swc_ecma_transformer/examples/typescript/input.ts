function getName(user: { name?: string } | undefined): string {
  return user?.name ?? "anonymous";
}
