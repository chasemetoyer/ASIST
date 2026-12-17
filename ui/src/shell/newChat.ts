// U1.3: New Chat, shared by the rail's entry, a project row's "+" and ⌘N. With no project it says a
// project comes first (inventory SH-26: it did nothing and said nothing), and a failure shows the
// server's message instead of nothing.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { chatPath, navigate, type Route } from "../router";

export const NO_PROJECT = "Create a project first: New project, under Projects.";

export function useNewChat(route: Route, notify: (text: string) => void) {
  const client = useQueryClient();
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const create = useMutation({
    mutationFn: (projectId: string) => api.createChat(projectId),
    onSuccess: (chat) => {
      void client.invalidateQueries({ queryKey: ["chats"] });
      navigate(chatPath(chat.projectId, chat.id));
    },
    onError: (e) => notify((e as Error).message),
  });
  const current = route.kind === "chat" || route.kind === "project" ? route.projectId : projects.data?.[0]?.id;
  return (projectId?: string) => {
    const target = projectId ?? current;
    if (!target) {
      // Until the projects have loaded, "none" isn't known yet.
      if (projects.isSuccess) notify(NO_PROJECT);
      return;
    }
    if (!create.isPending) create.mutate(target);
  };
}
