import {describe,it,expect,vi,afterEach} from 'vitest';
import {SocketService} from '../socket';
class FakeSocket {
 static OPEN=1;static instances:FakeSocket[]=[];readyState=0;onopen:(()=>void)|null=null;onclose:(()=>void)|null=null;onerror:(()=>void)|null=null;onmessage:((event:{data:string})=>void)|null=null;sent:string[]=[];
 constructor(_url:string){FakeSocket.instances.push(this)}send(value:string){this.sent.push(value)}
}
afterEach(()=>{vi.unstubAllGlobals();vi.useRealTimers();FakeSocket.instances=[]});
describe('explicit nonrecoverable experiment socket',()=>{
 it('queues before first connection but never replays after disconnect',()=>{vi.stubGlobal('WebSocket',FakeSocket);const service=new SocketService('ws://local',{reconnect:false});const msg={sender_id:'p',message:{type:'LabInspect' as const,payload:null}};service.sendMessage(msg);const socket=FakeSocket.instances[0];socket.readyState=1;socket.onopen?.();expect(socket.sent).toHaveLength(1);socket.readyState=3;socket.onclose?.();service.sendMessage(msg);expect(socket.sent).toHaveLength(1)});
 it('notifies closure and does not pretend automatic recovery',()=>{vi.useFakeTimers();vi.stubGlobal('WebSocket',FakeSocket);const service=new SocketService('ws://local',{reconnect:false});const listener=vi.fn();service.onConnection(listener);const socket=FakeSocket.instances[0];socket.onopen?.();socket.onclose?.();vi.advanceTimersByTime(4000);expect(listener.mock.calls).toEqual([[true],[false]]);expect(FakeSocket.instances).toHaveLength(1)});
 it('preserves legacy reconnect option outside experiment',()=>{vi.useFakeTimers();vi.stubGlobal('WebSocket',FakeSocket);new SocketService('ws://local');FakeSocket.instances[0].onclose?.();vi.advanceTimersByTime(2000);expect(FakeSocket.instances).toHaveLength(2)});
});
