import { Component, inject, HostListener } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { House } from '../shared/state';
import { DemoBar, Actions, Activity } from '../shared/kit';
@Component({selector:'app-root',imports:[FormsModule,DemoBar,Actions,Activity],templateUrl:'./app.html'})
export class App {
 s=inject(House);command='';view='overview';log=['Session initialized. Demo ledger ready.','Type help to see the available commands.'];
 @HostListener('document:keydown',['$event']) shortcut(event:KeyboardEvent){if((event.ctrlKey||event.metaKey)&&event.key==='k'){event.preventDefault();document.getElementById('command')?.focus();}}
 execute(){const raw=this.command.trim();if(!raw)return;this.command='';this.log.push('> '+raw);const [cmd,...args]=raw.split(/\s+/);switch(cmd.toLowerCase()){
 case 'help':this.log.push('balance · market · history · offers · send <person> · as <person> · new · clear');break;
 case 'balance':this.log.push(`${this.s.actor().display_name}: ${this.s.money(this.s.balance())} NC available`);break;
 case 'market':this.view='market';this.log.push('Market book opened.');break;
 case 'history':this.view='history';this.log.push('Account history opened.');break;
 case 'offers':this.s.open('offers');break;
 case 'new':this.s.open('create');break;
 case 'clear':this.log=[];break;
 case 'as':{const p=this.s.people().find(p=>p.username===args[0]?.toLowerCase());if(p){this.s.switchUser(p.username);this.log.push('Active account: '+p.display_name);}else this.log.push('Choose: nana, dad, mom, sam, ivy.');break;}
 case 'send':{const p=this.s.people().find(p=>p.username===args[0]?.toLowerCase());if(p&&p.id!==this.s.actor().id)this.s.pay(p.account);else if(!args.length)this.s.pay();else this.log.push('Choose another member: nana, dad, mom, sam, ivy.');break;}
 default:this.log.push('Unknown command. Type help.');
 }this.log=this.log.slice(-30);}
}
