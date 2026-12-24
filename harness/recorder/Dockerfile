FROM oven/bun:1.4.5-alpine
WORKDIR /app
COPY package.json bun.lock tsconfig.json ./
COPY src ./src
RUN mkdir -p /recordings && chown bun:bun /recordings
USER bun
ENV RECORDER_DIR=/recordings
ENTRYPOINT ["bun", "src/cli.ts"]
CMD ["record"]
