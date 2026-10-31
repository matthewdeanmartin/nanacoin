import { Component, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { House } from '../shared/state';
import { DemoBar, Actions, Activity, Card } from '../shared/kit';
@Component({selector:'app-root',imports:[FormsModule,DemoBar,Actions,Activity,Card],templateUrl:'./app.html'})
export class App {
 s=inject(House);tab='home';step=0;to='';amount='';memo='';
 key(k:string){if(k==='⌫'){this.amount=this.amount.slice(0,-1);return;}if(k==='.'&&this.amount.includes('.'))return;if(this.amount.length<12)this.amount+=k;}
 start(){this.tab='pay';this.step=0;this.to='';this.amount='';this.memo='';this.s.error.set('');}
 send(){if(this.s.send(this.to,this.amount,this.memo)){this.tab='home';this.step=0;}}
 name(){return this.s.people().find(p=>p.account===this.to)?.display_name;}
}
