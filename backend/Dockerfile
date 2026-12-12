FROM node:24-alpine AS dependencies

WORKDIR /app/backend
COPY backend/package.json backend/package-lock.json ./
RUN npm ci --omit=dev --ignore-scripts

FROM node:24-alpine

WORKDIR /app
COPY assets/data ./assets/data
COPY assets/generated ./assets/generated
COPY assets/images ./assets/images
COPY assets/vendor ./assets/vendor
COPY assets/wordlists ./assets/wordlists
COPY css ./css
COPY js ./js
COPY templates/exam-placeholder.html ./templates/exam-placeholder.html
COPY index.html ./index.html
COPY LICENSE ./LICENSE
COPY --from=dependencies /app/backend/node_modules ./backend/node_modules
COPY backend/package.json ./backend/package.json
COPY backend/src ./backend/src
COPY backend/migrations ./backend/migrations
COPY backend/scripts/migrate.mjs ./backend/scripts/migrate.mjs

WORKDIR /app/backend
ENV NODE_ENV=production
ENV HOST=0.0.0.0
ENV PORT=3000

EXPOSE 3000

USER node

CMD ["sh", "-c", "node scripts/migrate.mjs && node src/server.js"]
