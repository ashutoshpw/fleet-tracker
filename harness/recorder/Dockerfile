FROM oven/bun:1.4.5-alpine
WORKDIR /app
COPY package.json bun.lock tsconfig.json ./
COPY src ./src
RUN mkdir -p /recordings && chown bun:bun /recordings
USER bun
ENV NODE_ENV=production
ENV RECORDER_DIR=/recordings
ENV RECORDER_RETENTION_DAYS=14
ENTRYPOINT ["bun", "src/cli.ts"]
CMD ["record"]
