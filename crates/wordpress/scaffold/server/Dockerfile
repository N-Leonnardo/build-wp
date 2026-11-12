FROM node:22-alpine AS deps
WORKDIR /app/server
COPY server/package.json server/package-lock.json* ./
RUN if [ -f package-lock.json ]; then npm ci --omit=dev; else npm install --omit=dev; fi

FROM node:22-alpine
ENV NODE_ENV=production
WORKDIR /app
COPY --from=deps /app/server/node_modules ./server/node_modules
COPY server ./server
COPY content ./content
RUN mkdir -p /data/uploads && chown -R node:node /data/uploads
USER node
WORKDIR /app/server
EXPOSE 4000
CMD ["node", "src/index.js"]
