import {
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
  Outlet,
} from "@tanstack/react-router";
import { TopBar } from "@/components/shell/TopBar";
import { StatusRail } from "@/components/shell/StatusRail";
import { NotFound } from "@/views/NotFound";

// Each view is code-split into its own chunk and fetched on first
// navigation. This keeps the heavy graph views (which pull in xyflow /
// d3 / dagre) out of the initial bundle for users who land on a lighter
// route first. The shell (TopBar / StatusRail / NotFound) stays eager.
const XRay = lazyRouteComponent(() => import("@/views/XRay"), "XRay");
const FeatureCard = lazyRouteComponent(
  () => import("@/views/FeatureCard"),
  "FeatureCard",
);
const Trail = lazyRouteComponent(() => import("@/views/Trail"), "Trail");
const Board = lazyRouteComponent(() => import("@/views/Board"), "Board");
const Domain = lazyRouteComponent(() => import("@/views/Domain"), "Domain");

const rootRoute = createRootRoute({
  component: () => (
    <div className="flex h-full flex-col">
      <TopBar />
      <main className="flex-1 overflow-auto">
        <Outlet />
      </main>
      <StatusRail />
    </div>
  ),
  notFoundComponent: NotFound,
});

const xrayRoute = createRoute({ getParentRoute: () => rootRoute, path: "/", component: XRay });
const specRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/spec/$specId",
  component: FeatureCard,
});
const trailRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/trail/$specId",
  component: Trail,
});
const boardRoute = createRoute({ getParentRoute: () => rootRoute, path: "/board", component: Board });
const domainRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/domain/$domainId",
  component: Domain,
});

const routeTree = rootRoute.addChildren([xrayRoute, specRoute, trailRoute, boardRoute, domainRoute]);

export const router = createRouter({ routeTree });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
