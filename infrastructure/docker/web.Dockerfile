# syntax=docker/dockerfile:1.7
# Production image for the Next.js app (standalone output). Vercel builds the
# app natively; this image is for self-hosting and the local full stack.
FROM node:24-alpine AS base
RUN corepack enable
WORKDIR /repo

FROM base AS build
COPY pnpm-lock.yaml pnpm-workspace.yaml package.json ./
COPY apps/web/package.json apps/web/
COPY packages/ui/package.json packages/ui/
COPY packages/api-client/package.json packages/api-client/
RUN --mount=type=cache,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile --filter @kivanta/web...
COPY tsconfig.base.json ./
COPY packages packages
COPY apps/web apps/web
ENV NEXT_TELEMETRY_DISABLED=1
RUN pnpm --filter @kivanta/web build

FROM node:24-alpine AS runtime
WORKDIR /app
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1 PORT=3000 HOSTNAME=0.0.0.0
RUN addgroup -S kivanta && adduser -S kivanta -G kivanta
COPY --from=build --chown=kivanta:kivanta /repo/apps/web/.next/standalone ./
COPY --from=build --chown=kivanta:kivanta /repo/apps/web/.next/static ./apps/web/.next/static
COPY --from=build --chown=kivanta:kivanta /repo/apps/web/public ./apps/web/public
USER kivanta
EXPOSE 3000
CMD ["node", "apps/web/server.js"]
