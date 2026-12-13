// BBA Arcade signal server: the co-op handshake for every arcade game.
// Gameplay traffic never comes through here: browsers use this only to swap a few
// WebRTC handshake messages, then talk to each other directly.
import { DurableObject } from "cloudflare:workers";

const STUN = { iceServers: [{ urls: ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302"] }] };
// The games are hosted elsewhere (GitHub Pages): CORS lets them call this server (set "signal" in arcade.json, or ?signal=)
const ICE_HEADERS = { "Cache-Control": "no-store", "Access-Control-Allow-Origin": "*" };

export default {
	async fetch(request, env) {
		const url = new URL(request.url);

		// ICE servers for the browsers. Adds Cloudflare TURN (relay for strict networks) when configured.
		if (url.pathname === "/api/ice") {
			if (env.TURN_KEY_ID && env.TURN_KEY_API_TOKEN) {
				try {
					const r = await fetch(`https://rtc.live.cloudflare.com/v1/turn/keys/${env.TURN_KEY_ID}/credentials/generate-ice-servers`, {
						method: "POST",
						headers: { Authorization: `Bearer ${env.TURN_KEY_API_TOKEN}`, "Content-Type": "application/json" },
						body: JSON.stringify({ ttl: 86400 }),
					});
					if (r.ok) return Response.json(await r.json(), { headers: ICE_HEADERS });
				} catch (e) {}
			}
			return Response.json(STUN, { headers: ICE_HEADERS });
		}

		// Rooms by code, speaking the matchbox signaling protocol (bba-net). One Durable Object per code relays the handshake.
		// GET /api/room/CODE/status says whether a host is waiting (for a friendly "wrong code" message).
		const m = url.pathname.match(/^\/api\/room\/([A-Za-z0-9]{4,8})(\/status)?$/);
		if (m) {
			const stub = env.ROOMS.get(env.ROOMS.idFromName(m[1].toUpperCase()));
			if (m[2]) return stub.fetch(new Request(new URL("/status", url), { method: "GET" })).then((r) => new Response(r.body, { headers: { ...ICE_HEADERS, "Content-Type": "application/json" } }));
			if (request.headers.get("Upgrade") !== "websocket") return new Response("expected a websocket", { status: 426 });
			return stub.fetch(request);
		}

		if (url.pathname === "/" || url.pathname === "/api") return new Response("BBA Arcade signal server. Games connect to /api/room/<CODE> (matchbox protocol).", { headers: ICE_HEADERS });
		return new Response("not found", { status: 404, headers: ICE_HEADERS });
	},
};

// A room. Star topology: only the host is told about guests (NewPeer) and offers to them,
// so guests never connect to each other. Messages are matchbox's externally-tagged JSON:
//   server -> client: {"IdAssigned":id} {"NewPeer":id} {"PeerLeft":id} {"Signal":{"sender":id,"data":...}}
//   client -> server: {"Signal":{"receiver":id,"data":...}} or "KeepAlive"
export class Room extends DurableObject {
	peers() {
		return this.ctx.getWebSockets().map((ws) => ({ ws, a: ws.deserializeAttachment() || {} }));
	}

	async fetch(request) {
		const url = new URL(request.url);
		if (url.pathname === "/status") return Response.json({ host: this.peers().some((p) => p.a.role === "host"), n: this.peers().length });
		const role = url.searchParams.get("role") === "host" ? "host" : "guest";
		const [client, server] = Object.values(new WebSocketPair());
		this.ctx.acceptWebSocket(server);
		const host = this.peers().find((p) => p.a.role === "host" && p.ws !== server);
		const id = crypto.randomUUID();
		server.serializeAttachment({ role, id });
		if (role === "host" && host) server.close(4000, "taken");
		else if (role === "guest" && !host) server.close(4001, "nohost");
		else if (role === "guest" && this.peers().length > 8) server.close(4002, "full");
		else {
			server.send(JSON.stringify({ IdAssigned: id }));
			if (role === "guest") host.ws.send(JSON.stringify({ NewPeer: id }));
		}
		return new Response(null, { status: 101, webSocket: client });
	}

	async webSocketMessage(ws, message) {
		if (typeof message !== "string" || message.length > 65536) return;
		let msg;
		try { msg = JSON.parse(message); } catch (e) { return; }
		if (!msg || typeof msg !== "object" || !msg.Signal) return; // "KeepAlive" and anything else
		const me = ws.deserializeAttachment() || {};
		const to = msg.Signal.receiver;
		const target = this.peers().find((p) => p.a.id === to && p.ws !== ws);
		// guests may only signal the host
		if (!target || (me.role !== "host" && target.a.role !== "host")) return;
		target.ws.send(JSON.stringify({ Signal: { sender: me.id, data: msg.Signal.data } }));
	}

	async webSocketClose(ws) {
		const me = ws.deserializeAttachment() || {};
		for (const p of this.peers()) {
			if (p.ws === ws) continue;
			try {
				if (me.role === "host") { p.ws.send(JSON.stringify({ PeerLeft: me.id })); p.ws.close(4003, "host left"); }
				else if (p.a.role === "host") p.ws.send(JSON.stringify({ PeerLeft: me.id }));
			} catch (e) {}
		}
	}
}
