export default {
  name: "my-heat-app",
  apiPort: 4000,
  turbo: {
    unifiedRuntime: true,
    server: {
      host: "root@198.51.100.42", // Your datacenter server IP
      remoteDir: "/opt/heat-apps/my-heat-app",
      port: 4000,
      bladeEntry: "./server/blade.js",
    },
    routes: ["heat_access/heat.js", ".heat-cargo", "tunnel"],
  },
};
